import { expect, test } from 'vitest';
import { failure, FakeCore, settled } from '../test/fakeCore';
import { logFailure } from './logFailure';

test('writes what failed and why as the window Log line, the error as the core gave it', async () => {
  const core = new FakeCore();

  logFailure(core, 'Showing the window failed')({ code: 'windowNotShown' });
  logFailure(core, 'Reading the version failed')(new Error('IPC closed'));
  await settled();

  expect(core.callsOf('logWindowFailure')).toEqual([
    ['Showing the window failed: {"code":"windowNotShown"}'],
    ['Reading the version failed: Error: IPC closed'],
  ]);
});

test('a Log line the core can not write ends there, with nothing left to reject', async () => {
  const core = new FakeCore();
  core.answer('logWindowFailure', failure({ code: 'localStoreFailed' }));

  logFailure(core, 'Showing the window failed')({ code: 'windowNotShown' });
  // A rejection left unhandled would fail this test: Vitest reports it as an error.
  await settled();

  expect(core.callsOf('logWindowFailure')).toHaveLength(1);
});
