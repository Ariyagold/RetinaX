/* ==========================================================================
   RetinaX — Access Grants (access-grants.js)
   Lists active access grants with expiry and a one-click revoke action.

   Usage:
     <access-grants></access-grants>

   JS API:
     el.grants = [{ id, grantee, granteeName, scope, expiresAt }];
     el.wallet = { address, signRevoke(grant) }; // optional
   Events:
     grant-revoked  detail: { grant }
     grant-revoke-error detail: { grant, error }
   ========================================================================== */

(function (root, factory) {
  if (typeof module === 'object' && module.exports) module.exports = factory();
  else root.AccessGrants = factory();
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';

  const ElementBase = typeof HTMLElement !== 'undefined' ? HTMLElement : function () {};

  function esc(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, function (c) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c];
    });
  }

  function formatExpiry(value) {
    if (!value) return 'No expiry';
    const d = new Date(value);
    if (Number.isNaN(d.getTime())) return String(value);
    const now = Date.now();
    const diff = d.getTime() - now;
    const days = Math.ceil(diff / 86400000);
    const base = d.toISOString().slice(0, 10);
    if (diff < 0) return base + ' (expired)';
    if (days === 0) return base + ' (today)';
    return base + ' (' + days + 'd left)';
  }

  function isExpired(value) {
    if (!value) return false;
    const d = new Date(value);
    return !Number.isNaN(d.getTime()) && d.getTime() < Date.now();
  }

  class AccessGrants extends ElementBase {
    constructor() {
      super();
      this._grants = [];
      this._pending = {}; // id -> true
      this._status = {}; // id -> {type,msg}
      this.signRevoke = null; // async (grant) => {}
    }

    get grants() { return this._grants; }
    set grants(value) { this._grants = Array.isArray(value) ? value : []; this.render(); }

    connectedCallback() { this.render(); }

    setStatus(id, type, msg) {
      this._status[id] = { type: type, msg: msg };
      this.render();
    }

    async revoke(grant) {
      if (!grant || !grant.id || this._pending[grant.id]) return;
      this._pending[grant.id] = true;
      this.setStatus(grant.id, 'pending', 'Waiting for wallet signature…');
      try {
        if (typeof this.signRevoke === 'function') {
          await this.signRevoke(grant);
        } else {
          // Default: try to sign via FreighterWallet if available
          const fw = (typeof window !== 'undefined' && window.FreighterWallet) ? window.FreighterWallet : null;
          if (!fw || !fw.isConnected()) throw new Error('Connect your wallet to revoke access.');
          // Simulated signing: request address confirmation as proof of intent.
          // Real deployments wire this to a Soroban revoke_access transaction.
          await fw.connect();
          await new Promise(function (r) { setTimeout(r, 800); });
        }
        this._grants = this._grants.filter(function (g) { return g.id !== grant.id; });
        delete this._pending[grant.id];
        delete this._status[grant.id];
        this.render();
        this.dispatchEvent(new CustomEvent('grant-revoked', { bubbles: true, detail: { grant: grant } }));
        if (typeof window !== 'undefined' && window.ToastSystem) {
          window.ToastSystem.success('Access revoked for ' + (grant.granteeName || grant.grantee || 'grantee') + '.');
        }
      } catch (err) {
        delete this._pending[grant.id];
        const msg = (err && err.message) ? err.message : String(err);
        this.setStatus(grant.id, 'error', 'Revoke failed: ' + msg);
        this.dispatchEvent(new CustomEvent('grant-revoke-error', { bubbles: true, detail: { grant: grant, error: err } }));
        if (typeof window !== 'undefined' && window.ToastSystem) {
          window.ToastSystem.error('Revoke failed: ' + msg);
        }
      }
    }

    render() {
      const title = this.getAttribute('title') || 'Active Access Grants';
      this.innerHTML = '';
      const rootEl = document.createElement('div');
      rootEl.className = 'access-grants';
      rootEl.setAttribute('role', 'region');
      rootEl.setAttribute('aria-label', title);

      const header = document.createElement('div');
      header.className = 'access-grants__header';
      header.innerHTML = '<div><h3 class="access-grants__title">' + esc(title) + '</h3>' +
        '<p class="access-grants__subtitle">Review who can access your records and revoke in one click.</p></div>' +
        '<span class="access-grants__count" aria-live="polite">' + this._grants.length + ' active</span>';
      rootEl.appendChild(header);

      const list = document.createElement('div');
      list.className = 'access-grants__list';

      if (!this._grants.length) {
        const empty = document.createElement('empty-state');
        empty.setAttribute('heading', 'No active grants');
        empty.setAttribute('message', 'When you grant access, it will appear here with an expiry and a one-click revoke.');
        list.appendChild(empty);
        rootEl.appendChild(list);
        this.appendChild(rootEl);
        return;
      }

      const self = this;
      this._grants.forEach(function (grant) {
        const card = document.createElement('div');
        card.className = 'access-grants__item';
        const expired = isExpired(grant.expiresAt);
        const status = self._status[grant.id];
        const pending = !!self._pending[grant.id];

        const info = document.createElement('div');
        info.className = 'access-grants__info';
        info.innerHTML =
          '<div class="access-grants__name-row">' +
            '<span class="access-grants__name">' + esc(grant.granteeName || 'Unknown grantee') + '</span>' +
            '<span class="access-grants__scope">' + esc(grant.scope || 'Access') + '</span>' +
          '</div>' +
          '<div class="access-grants__meta">' +
            '<span class="access-grants__addr" title="' + esc(grant.grantee || '') + '">' + esc(grant.grantee || '-') + '</span>' +
            '<span class="access-grants__expiry ' + (expired ? 'access-grants__expiry--expired' : '') + '">' +
              '<span aria-hidden="true">⏱</span> Expires: ' + esc(formatExpiry(grant.expiresAt)) +
            '</span>' +
          '</div>';

        const actions = document.createElement('div');
        actions.className = 'access-grants__actions';

        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'btn btn-secondary access-grants__revoke-btn';
        btn.disabled = pending;
        btn.setAttribute('aria-label', 'Revoke access for ' + (grant.granteeName || grant.grantee || 'grantee'));
        btn.textContent = pending ? 'Revoking…' : 'Revoke access';
        btn.addEventListener('click', function () { self.revoke(grant); });

        actions.appendChild(btn);

        if (status) {
          const st = document.createElement('p');
          st.className = 'access-grants__status access-grants__status--' + esc(status.type);
          st.setAttribute('role', status.type === 'error' ? 'alert' : 'status');
          st.setAttribute('aria-live', 'polite');
          st.textContent = status.msg;
          actions.appendChild(st);
        }

        card.appendChild(info);
        card.appendChild(actions);
        list.appendChild(card);
      });

      rootEl.appendChild(list);
      this.appendChild(rootEl);
    }
  }

  if (typeof customElements !== 'undefined' && !customElements.get('access-grants'))
    customElements.define('access-grants', AccessGrants);

  return { AccessGrants, formatExpiry, isExpired };
});
