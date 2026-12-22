/* ==========================================================================
   RetinaX — Insurance Claims (insurance-claims.js)
   Lists insurance claims with status and amount.

   Usage:
     <insurance-claims></insurance-claims>

   Set claims via JS property:
     el.claims = [{ id, provider, service, amount, currency, status, submitted_at }];
   States: loading, error (attributes/properties), or empty when no claims.
   ========================================================================== */

(function (root, factory) {
  if (typeof module === 'object' && module.exports) module.exports = factory();
  else root.InsuranceClaims = factory();
})(typeof self !== 'undefined' ? self : this, function () {
  'use strict';

  const ElementBase = typeof HTMLElement !== 'undefined' ? HTMLElement : function () {};

  const STATUS = {
    approved: { label: 'Approved', cls: 'insurance-claims__status--approved' },
    pending: { label: 'Pending', cls: 'insurance-claims__status--pending' },
    denied: { label: 'Denied', cls: 'insurance-claims__status--denied' },
    processing: { label: 'Processing', cls: 'insurance-claims__status--processing' },
  };

  function esc(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, function (c) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c];
    });
  }

  function normalizeStatus(value) {
    const key = String(value || '').toLowerCase().trim();
    return STATUS[key] || { label: value || 'Unknown', cls: 'insurance-claims__status--unknown' };
  }

  function formatAmount(amount, currency) {
    const n = Number(amount);
    const cur = currency || 'USD';
    if (!Number.isFinite(n)) return esc(String(amount ?? '-')) + ' ' + esc(cur);
    try {
      return new Intl.NumberFormat('en-US', { style: 'currency', currency: cur }).format(n);
    } catch (_) {
      return esc(n.toFixed(2)) + ' ' + esc(cur);
    }
  }

  function formatDate(value) {
    if (!value) return '-';
    const d = new Date(value);
    if (Number.isNaN(d.getTime())) return esc(String(value));
    return d.toISOString().slice(0, 10);
  }

  class InsuranceClaims extends ElementBase {
    constructor() {
      super();
      this._claims = [];
      this._loading = false;
      this._error = '';
    }

    get claims() { return this._claims; }
    set claims(value) { this._claims = Array.isArray(value) ? value : []; this.render(); }
    get loading() { return this._loading; }
    set loading(value) { this._loading = Boolean(value); this.render(); }
    get error() { return this._error; }
    set error(value) { this._error = String(value || ''); this.render(); }

    connectedCallback() { this.render(); }

    render() {
      const title = this.getAttribute('title') || 'Insurance Claims';
      this.innerHTML = '';
      const rootEl = document.createElement('div');
      rootEl.className = 'insurance-claims';
      rootEl.setAttribute('role', 'region');
      rootEl.setAttribute('aria-label', title);

      const header = document.createElement('div');
      header.className = 'insurance-claims__header';
      header.innerHTML = '<h3 class="insurance-claims__title">' + esc(title) + '</h3>' +
        '<span class="insurance-claims__count" aria-live="polite">' + (this._claims.length) + ' claim' + (this._claims.length === 1 ? '' : 's') + '</span>';
      rootEl.appendChild(header);

      const body = document.createElement('div');
      body.className = 'insurance-claims__body';

      if (this._loading) {
        body.innerHTML = '<p class="insurance-claims__state insurance-claims__state--loading" role="status">Loading claims…</p>';
        rootEl.appendChild(body); this.appendChild(rootEl); return;
      }
      if (this._error) {
        body.innerHTML = '<p class="insurance-claims__state insurance-claims__state--error" role="alert">' + esc(this._error) + '</p>';
        rootEl.appendChild(body); this.appendChild(rootEl); return;
      }
      if (!this._claims.length) {
        const empty = document.createElement('empty-state');
        empty.setAttribute('heading', 'No claims yet');
        empty.setAttribute('message', 'Insurance claims for this account will appear here.');
        body.appendChild(empty);
        rootEl.appendChild(body); this.appendChild(rootEl); return;
      }

      const tableWrap = document.createElement('div');
      tableWrap.className = 'insurance-claims__table-wrap';
      const table = document.createElement('table');
      table.className = 'insurance-claims__table';
      table.innerHTML =
        '<caption class="insurance-claims__caption">Insurance claims with status and amount</caption>' +
        '<thead><tr>' +
          '<th scope="col">Claim ID</th>' +
          '<th scope="col">Provider</th>' +
          '<th scope="col">Service</th>' +
          '<th scope="col">Submitted</th>' +
          '<th scope="col">Amount</th>' +
          '<th scope="col">Status</th>' +
        '</tr></thead>';
      const tbody = document.createElement('tbody');
      this._claims.forEach(function (c) {
        const st = normalizeStatus(c.status);
        const tr = document.createElement('tr');
        tr.innerHTML =
          '<td data-label="Claim ID"><span class="insurance-claims__id">' + esc(c.id || '-') + '</span></td>' +
          '<td data-label="Provider">' + esc(c.provider || '-') + '</td>' +
          '<td data-label="Service">' + esc(c.service || '-') + '</td>' +
          '<td data-label="Submitted">' + formatDate(c.submitted_at) + '</td>' +
          '<td data-label="Amount" class="insurance-claims__amount">' + formatAmount(c.amount, c.currency) + '</td>' +
          '<td data-label="Status"><span class="insurance-claims__status ' + st.cls + '">' + esc(st.label) + '</span></td>';
        tbody.appendChild(tr);
      });
      table.appendChild(tbody);
      tableWrap.appendChild(table);
      body.appendChild(tableWrap);
      rootEl.appendChild(body);
      this.appendChild(rootEl);
    }
  }

  if (typeof customElements !== 'undefined' && !customElements.get('insurance-claims'))
    customElements.define('insurance-claims', InsuranceClaims);

  return { InsuranceClaims, normalizeStatus, formatAmount, formatDate, STATUS };
});
