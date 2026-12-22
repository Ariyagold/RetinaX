const test = require('node:test');
const assert = require('node:assert/strict');
const { formatExpiry, isExpired } = require('./access-grants.js');

test('formatExpiry returns No expiry for missing value', () => {
  assert.equal(formatExpiry(''), 'No expiry');
  assert.equal(formatExpiry(null), 'No expiry');
});

test('formatExpiry marks past dates as expired', () => {
  const past = new Date(Date.now() - 86400000 * 2).toISOString();
  const out = formatExpiry(past);
  assert.match(out, /expired/);
});

test('formatExpiry shows days left for future dates', () => {
  const future = new Date(Date.now() + 86400000 * 5).toISOString();
  const out = formatExpiry(future);
  assert.match(out, /left/);
});

test('isExpired detects expired dates', () => {
  assert.equal(isExpired(new Date(Date.now() - 86400000).toISOString()), true);
  assert.equal(isExpired(new Date(Date.now() + 86400000).toISOString()), false);
  assert.equal(isExpired(''), false);
});
