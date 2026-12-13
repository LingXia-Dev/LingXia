// The Crimson Comet's layout. Headings are compass degrees (0 = north = -Z, 90 = east = +X), pitch is positive
// uphill. Each node starts a section tag that runs until the next tagged node.
export const NODES = [
  // station, then the turn that feeds the lift
  { p: [14, 3.2, 135], h: 270, tag: 'station' },
  { p: [6, 3.2, 135], h: 270, tag: 'feed' },
  { p: [-15, 3.3, 114], h: 360 },
  { p: [-15, 3.6, 104], h: 360, tag: 'lift' },
  { p: [-15, 6.2, 95], h: 360, pitch: 32 },
  { p: [-15, 59.5, 9.7], h: 360, pitch: 32 },
  { p: [-15, 65, -9.4], h: 360, tag: 'top' },
  { p: [-15, 65, -13], h: 360, tag: 'drop' },
  // the first drop: over the crest, 86 degrees, then a long pull-out
  { p: [-15, 56.6, -22], h: 360, pitch: -86 },
  { p: [-15, 33, -23.7], h: 360, pitch: -86 },
  { p: [-15, 2.6, -55.8], h: 360 },
  { p: [-15, 2.6, -61], h: 360, tag: 'loop' },
  // vertical loop (generated), heartline offset to the east so entry and exit clear each other
  { element: 'loop', bottomRadius: 30, topRadius: 11.5, offset: 5.2 },
  // rising right-hander to the corkscrew
  { p: [-9.8, 3.4, -102], h: 360, tag: 'turn1' },
  { p: [2, 10.5, -135], h: 402, pitch: 13 },
  { p: [24, 16.2, -153], h: 438, pitch: 5 },
  { p: [42, 16, -157], h: 450, tag: 'corkscrew' },
  { element: 'corkscrew', length: 62, radius: 2.8, dir: 1 },
  { p: [108, 15.6, -157], h: 450, pitch: -4, tag: 'turn2' },
  { p: [129, 11.8, -145], h: 495, pitch: -11 },
  { p: [136, 8.2, -121], h: 540, pitch: -6 },
  // airtime hills down the east side
  { p: [136, 6.6, -103], h: 540, tag: 'hills' },
  { p: [136, 13.2, -73], h: 540 },
  { p: [136, 6.4, -43], h: 540 },
  { p: [136, 12.6, -13], h: 540 },
  { p: [135.5, 8, 16], h: 541 },
  // the dive: swing round and skim the lake past the islet and its palms
  { p: [127, 9.4, 38], h: 582, tag: 'dive' },
  { p: [107, 10.6, 49], h: 630 },
  { p: [88, 8.8, 40], h: 672, pitch: -7 },
  { p: [74, 4.2, 16], h: 693, pitch: -11 },
  { p: [63, 1.2, -16], h: 702, pitch: -2, tag: 'skim' },
  { p: [53.4, 1.1, -52], h: 695 },
  // hairpin round the north of the islet (a true 21 m arc)
  { p: [43.4, 1.7, -62.2], h: 655, pitch: 2 },
  { p: [27.3, 2.4, -62.9], h: 610 },
  { p: [16, 2.8, -53], h: 568 },
  { p: [13.6, 2.9, -43], h: 540 },
  // the tunnel under the rock
  { p: [14, 3.0, -30], h: 538, tag: 'tunnel' },
  { p: [17, 2.6, -6], h: 531 },
  { p: [21, 2.9, 18], h: 531 },
  { p: [27, 3.3, 39], h: 524, tag: 'return' },
  { p: [37, 5.4, 58], h: 507, pitch: 5 },
  { p: [53, 6.8, 75], h: 492 },
  { p: [68, 6.4, 91], h: 515, pitch: -2 },
  { p: [76, 5.0, 112], h: 550, pitch: -3, tag: 'brake' },
  { p: [70, 3.6, 129], h: 603, pitch: -2 },
  { p: [54, 3.2, 135], h: 630 },
  { p: [30, 3.2, 135], h: 630, tag: 'platform' },
];

export const RIDE = {
  gauge: 1.1,          // rail centres
  liftSpeed: 4.7,      // m/s
  feedSpeed: 5.4,
  stationSpeed: 2.8,
  brakeSpeed: 5.6,
  minSpeed: 6.5,       // drive tyres keep the train from stalling out on the course
  cars: 4,
  carSpacing: 2.75,    // car centre to car centre along the track
  railOffset: 0.0,
};
