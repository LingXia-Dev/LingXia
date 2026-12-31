import { after, before } from 'node:test';

// The waits of a source alone do not keep Node running, and a test that waits for one would be canceled.
let awake;
before(() => { awake = setInterval(() => {}, 1000); });
after(() => clearInterval(awake));
