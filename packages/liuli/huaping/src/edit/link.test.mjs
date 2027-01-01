// What a typed address becomes, before it is on the drawing for good.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { linkAddress } from './link.ts';

test('an address is completed as a person means it, and what cannot be opened is none', () => {
  const read = {
    'example.com/a b': 'https://example.com/a%20b', ' https://example.com ': 'https://example.com', '//example.com': 'https://example.com',
    'localhost:5173/x': 'http://localhost:5173/x', '例子.中国': 'https://例子.中国', 'ana@example.com': 'mailto:ana@example.com',
    'HTTP://Example.com?q=1#a': 'HTTP://Example.com?q=1#a', 'tel:+8610': 'tel:+8610',
  };
  for (const [typed, address] of Object.entries(read)) assert.equal(linkAddress(typed), address, typed);
  for (const typed of ['', 'notes', 'see below', 'https://', 'https:/example.com', 'mailto:', 'javascript:alert(1)', ' JavaScript:alert(1)', 'data:text/html,x', 'file:///etc/hosts', '#a']) assert.equal(linkAddress(typed), null, typed);
});
