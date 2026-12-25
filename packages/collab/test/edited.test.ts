import { describe, expect, it } from 'vitest';
import { CollabClient, trackEdits, type SocketLike } from '../src';

const SEED = new Uint8Array([0, 2, 1, 8]);
const EDIT = new Uint8Array([0, 2, 1, 9]);
const UNEDITED = '{"type":"unedited"}';

class Replica {
  out: Uint8Array[] = [];
  // A private member: methods must run on the replica itself, as with `WasmCollab`.
  #own = 1;
  seed() {
    this.out.push(SEED);
  }
  applyLocal() {
    if (this.#own) this.#own = 2;
    this.out.push(EDIT);
  }
  receive(f: Uint8Array) {
    return f[1] === 0 ? [new Uint8Array([0, 1, 1, 8])] : [];
  }
  drainOutbox() {
    return this.out.splice(0);
  }
}

function room() {
  const { replica, edited } = trackEdits(new Replica());
  const sent: (string | Uint8Array)[] = [];
  const ws: SocketLike = {
    binaryType: '',
    readyState: 1,
    onopen: null,
    onmessage: null,
    onclose: null,
    onerror: null,
    send: (d) => void sent.push(d),
    close: () => {},
  };
  const client = new CollabClient({
    url: 'ws://x/collab/1',
    sessionId: 's',
    sessionToken: 't',
    engine: {
      start: () => new Uint8Array([0, 0, 1, 0]),
      receive: (f) => replica.receive(f),
      drainOutbox: () => replica.drainOutbox(),
    },
    edited,
    socket: () => ws,
    network: null,
  });
  client.connect();
  ws.onopen?.({});
  sent.length = 0;
  return { replica, client, sent, ws };
}

describe('updates without edits', () => {
  it('announces the file as it was opened, however often it is sent', () => {
    const { replica, client, sent, ws } = room();
    replica.seed();
    client.flush();
    ws.onmessage?.({ data: new Uint8Array([0, 0, 1, 0]) });
    expect(sent).toEqual([UNEDITED, SEED, UNEDITED, new Uint8Array([0, 1, 1, 8])]);
    client.close();
  });

  it('announces nothing once somebody has edited', () => {
    const own = room();
    own.replica.seed();
    own.replica.applyLocal();
    own.client.flush();
    expect(own.sent).toEqual([SEED, EDIT]);
    own.client.close();

    // What another participant typed must not be taken for the opened file either.
    const other = room();
    other.ws.onmessage?.({ data: EDIT });
    other.replica.seed();
    other.client.flush();
    expect(other.sent).toEqual([SEED]);
    other.client.close();
  });
});
