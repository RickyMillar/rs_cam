import { expect, test } from 'vitest';
import { firstAbove } from './bodies';

test('the first index above a value', () => {
  const moves = [1, 1, 2, 2, 5];
  expect(firstAbove(moves, 0)).toBe(0);
  expect(firstAbove(moves, 1)).toBe(2);
  expect(firstAbove(moves, 4)).toBe(4);
  expect(firstAbove(moves, 5)).toBe(5);
});
