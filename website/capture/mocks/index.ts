import { defineMocks } from '@lingxia/logic/mocks';

export default defineMocks({
  'GET **/trips/lakeside': { json: { id: 'lakeside', km: 26.4, stages: 3 }, delayMs: 84 },
  'GET **/weather': { json: { wind: 60, dry: true }, delayMs: 212 },
  'GET **/huts': { json: [{ id: 'north-shore', beds: 4 }, { id: 'ridge', beds: 1 }], delayMs: 146 },
  'GET **/huts/old-mill': { status: 404, json: { reason: 'closed' }, delayMs: 61 },
  'POST **/lists/packing': { status: 201, json: { saved: 8 }, delayMs: 118 },
  'GET **/ferries': { json: [{ at: '09:30' }, { at: '14:10' }], delayMs: 640 },
});
