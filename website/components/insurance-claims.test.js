const test = require('node:test');
const assert = require('node:assert/strict');
const { normalizeStatus, formatAmount, formatDate, STATUS } = require('./insurance-claims.js');

test('normalizeStatus maps known statuses', () => {
  assert.equal(normalizeStatus('approved').label, 'Approved');
  assert.equal(normalizeStatus('PENDING').cls, STATUS.pending.cls);
  assert.equal(normalizeStatus('denied').label, 'Denied');
});

test('normalizeStatus falls back for unknown', () => {
  const s = normalizeStatus('mystery');
  assert.equal(s.label, 'mystery');
  assert.match(s.cls, /unknown/);
});

test('formatAmount formats USD amounts', () => {
  const out = formatAmount(320.5, 'USD');
  assert.match(out, /320/);
  assert.match(out, /\$|USD/);
});

test('formatAmount handles invalid amount', () => {
  assert.match(formatAmount('x', 'USD'), /x/);
});

test('formatDate formats ISO dates and handles empty', () => {
  assert.equal(formatDate('2026-05-18'), '2026-05-18');
  assert.equal(formatDate(''), '-');
});
