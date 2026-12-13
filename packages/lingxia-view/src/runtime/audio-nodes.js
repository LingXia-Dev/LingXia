// The Web Audio node table: each standard node's factory and constructor, and whether the View
// mixer renders it. The runtime installs the factories of the mixed ones; the compiler refuses
// calls to the rest.

/** @type {{ factory: string, constructor: string, name: string, mixed: boolean }[]} */
export const AUDIO_NODES = [
  { factory: 'createGain', constructor: 'GainNode', name: 'gain', mixed: true },
  { factory: 'createStereoPanner', constructor: 'StereoPannerNode', name: 'stereo panner', mixed: true },
  { factory: 'createPanner', constructor: 'PannerNode', name: 'panner', mixed: true },
  { factory: 'createBiquadFilter', constructor: 'BiquadFilterNode', name: 'biquad filter', mixed: true },
  { factory: 'createBufferSource', constructor: 'AudioBufferSourceNode', name: 'buffer source', mixed: true },
  { factory: 'createOscillator', constructor: 'OscillatorNode', name: 'oscillator', mixed: true },
  { factory: 'createDynamicsCompressor', constructor: 'DynamicsCompressorNode', name: 'dynamics compressor', mixed: true },
  { factory: 'createAnalyser', constructor: 'AnalyserNode', name: 'analyser', mixed: false },
  { factory: 'createDelay', constructor: 'DelayNode', name: 'delay', mixed: false },
  { factory: 'createConvolver', constructor: 'ConvolverNode', name: 'convolver', mixed: false },
  { factory: 'createWaveShaper', constructor: 'WaveShaperNode', name: 'wave shaper', mixed: false },
  { factory: 'createChannelSplitter', constructor: 'ChannelSplitterNode', name: 'channel splitter', mixed: false },
  { factory: 'createChannelMerger', constructor: 'ChannelMergerNode', name: 'channel merger', mixed: false },
  { factory: 'createConstantSource', constructor: 'ConstantSourceNode', name: 'constant source', mixed: false },
  { factory: 'createIIRFilter', constructor: 'IIRFilterNode', name: 'IIR filter', mixed: false },
  { factory: 'createPeriodicWave', constructor: 'PeriodicWave', name: 'periodic wave', mixed: false },
  { factory: 'createScriptProcessor', constructor: 'ScriptProcessorNode', name: 'script processor', mixed: false },
  { factory: 'createMediaElementSource', constructor: 'MediaElementAudioSourceNode', name: 'media element source', mixed: false },
  { factory: 'createMediaStreamSource', constructor: 'MediaStreamAudioSourceNode', name: 'media stream source', mixed: false },
  { factory: 'createMediaStreamDestination', constructor: 'MediaStreamAudioDestinationNode', name: 'media stream destination', mixed: false },
];

/** Context classes and members outside the node table that View audio lacks. */
export const AUDIO_MISSING_CONSTRUCTORS = ['OfflineAudioContext', 'AudioWorkletNode'];
export const AUDIO_MISSING_MEMBERS = ['audioWorklet'];
