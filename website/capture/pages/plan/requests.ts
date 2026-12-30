const api = 'https://api.lakeside.example';

/** What a walking app asks its server for, answered by `mocks/`: rows for the picture of the Inspector. */
export async function loadTrip() {
  const trip = await fetch(`${api}/trips/lakeside`).then(r => r.json()) as { stages: number };
  await Promise.all(['/weather?day=2027-06-19', '/huts?near=lake', '/ferries?from=north-shore', '/huts/old-mill'].map(path => fetch(api + path)));
  await fetch(`${api}/lists/packing`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ items: 8 }) });
  console.log(`Trip loaded, ${trip.stages} stages`);
}
