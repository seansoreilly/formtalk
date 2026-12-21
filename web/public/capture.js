// Turns microphone audio into 16 kHz, 16-bit mono, in blocks of 40 ms.
const RATE = 16000;
const BLOCK = 640;

class Capture extends AudioWorkletProcessor {
  constructor() {
    super();
    this.step = sampleRate / RATE;
    this.need = this.step;
    this.sum = 0;
    this.count = 0;
    this.block = new Int16Array(BLOCK);
    this.filled = 0;
  }

  process([input]) {
    for (const sample of input?.[0] ?? []) {
      // Averaging the samples in each step also filters out most of what 16 kHz can't hold.
      this.sum += sample;
      this.count += 1;
      this.need -= 1;
      if (this.need > 0) continue;
      this.need += this.step;
      const value = Math.max(-1, Math.min(1, this.sum / this.count));
      this.sum = 0;
      this.count = 0;
      this.block[this.filled++] = value * 32767;
      if (this.filled === BLOCK) {
        this.port.postMessage(this.block.buffer, [this.block.buffer]);
        this.block = new Int16Array(BLOCK);
        this.filled = 0;
      }
    }
    return true;
  }
}

registerProcessor("capture", Capture);
