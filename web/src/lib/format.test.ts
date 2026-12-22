import { expect, test } from 'vitest';
import { clock, duration, num, parseNumber, ranges } from './format';

test('a typed number is read, and other text is refused', () => {
  expect(parseNumber('12.5')).toBe(12.5);
  expect(parseNumber(' -3 ')).toBe(-3);
  expect(parseNumber('')).toBeNull();
  expect(parseNumber('wood')).toBeNull();
});

test('a number shows no zeros that it does not need', () => {
  expect(num(1.5)).toBe('1.5');
  expect(num(2)).toBe('2');
  expect(num(0.12345, 3)).toBe('0.123');
});

test('a list of numbers is short', () => {
  expect(ranges([1, 2, 3, 5])).toBe('1 to 3, 5');
});

test('a time that is not known gives no wrong time', () => {
  for (const f of [clock, duration]) expect(f(null)).not.toMatch(/\d/);
  expect(clock(3661)).toBe('1:01:01');
});
