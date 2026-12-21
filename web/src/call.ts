import { type Field, path } from "./api";

const PLAYBACK_RATE = 24000;

export interface CallEvents {
  ready: () => void;
  caption: (who: "user" | "agent", text: string) => void;
  turnComplete: () => void;
  field: (field: Field) => void;
  review: () => void;
  asking: (field: string | null) => void;
  error: (message: string) => void;
  /** `lost` means the connection dropped without either side ending the call. */
  ended: (lost: boolean) => void;
}

type Message =
  | { type: "ready" | "interrupted" | "turn_complete" | "review" | "tool" }
  | { type: "ended"; reason: string }
  | { type: "asking"; field: string | null }
  | { type: "caption"; who: "user" | "agent"; text: string }
  | { type: "field"; field: Field }
  | { type: "error"; message: string };

/** One conversation: microphone in, speaker out, and form updates. */
export class Call {
  private readonly audio = new AudioContext();
  private readonly socket: WebSocket;
  private readonly playing = new Set<AudioBufferSourceNode>();
  private playUntil = 0;
  private microphone: MediaStream | null = null;
  private closed = false;

  /** Must be created from a click, or the browser won't allow sound. */
  constructor(
    formId: string,
    private readonly on: CallEvents,
  ) {
    void this.audio.resume();
    const url = new URL(`${path(formId)}/voice`, location.href);
    url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
    this.socket = new WebSocket(url);
    this.socket.binaryType = "arraybuffer";
    this.socket.onopen = () => this.send({ type: "start" });
    this.socket.onmessage = ({ data }: MessageEvent<ArrayBuffer | string>) => {
      if (typeof data === "string") this.handle(JSON.parse(data) as Message);
      else this.play(data);
    };
    this.socket.onclose = () => this.end(true);
  }

  private send(message: object): void {
    if (this.socket.readyState === WebSocket.OPEN) this.socket.send(JSON.stringify(message));
  }

  private handle(message: Message): void {
    switch (message.type) {
      case "ready":
        this.on.ready();
        break;
      case "caption":
        this.on.caption(message.who, message.text);
        break;
      case "turn_complete":
        this.on.turnComplete();
        break;
      case "field":
        this.on.field(message.field);
        break;
      case "review":
        this.on.review();
        break;
      case "asking":
        this.on.asking(message.field);
        break;
      case "error":
        this.on.error(message.message);
        break;
      case "interrupted":
        this.silence();
        break;
      case "ended":
        if (message.reason === "time limit")
          this.on.error(
            "Time's up for this call. Your answers are saved, so you can keep talking.",
          );
        this.end();
        break;
    }
  }

  private play(data: ArrayBuffer): void {
    const pcm = new Int16Array(data, 0, Math.floor(data.byteLength / 2));
    if (pcm.length === 0 || this.closed) return;
    const buffer = this.audio.createBuffer(1, pcm.length, PLAYBACK_RATE);
    buffer.copyToChannel(
      Float32Array.from(pcm, (v) => v / 32768),
      0,
    );
    const source = this.audio.createBufferSource();
    source.buffer = buffer;
    source.connect(this.audio.destination);
    source.onended = () => this.playing.delete(source);
    // A small lead hides gaps between network messages.
    const start = Math.max(this.playUntil, this.audio.currentTime + 0.05);
    source.start(start);
    this.playUntil = start + buffer.duration;
    this.playing.add(source);
  }

  private silence(): void {
    for (const source of this.playing) source.stop();
    this.playing.clear();
    this.playUntil = 0;
  }

  async startMicrophone(): Promise<void> {
    // An earlier try may have got the microphone and then failed.
    for (const track of this.microphone?.getTracks() ?? []) track.stop();
    const stream = await navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: true, noiseSuppression: true, channelCount: 1 },
    });
    if (this.closed) {
      for (const track of stream.getTracks()) track.stop();
      return;
    }
    this.microphone = stream;
    await this.audio.audioWorklet.addModule("/capture.js");
    const capture = new AudioWorkletNode(this.audio, "capture", { numberOfOutputs: 0 });
    capture.port.onmessage = ({ data }: MessageEvent<ArrayBuffer>) => {
      const live = stream.getAudioTracks().some((track) => track.enabled);
      if (live && this.socket.readyState === WebSocket.OPEN) this.socket.send(data);
    };
    this.audio.createMediaStreamSource(stream).connect(capture);
  }

  mute(muted: boolean): void {
    for (const track of this.microphone?.getAudioTracks() ?? []) track.enabled = !muted;
    if (muted) this.send({ type: "mic_off" });
  }

  say(text: string): void {
    this.silence();
    this.send({ type: "text", text });
  }

  end(lost = false): void {
    if (this.closed) return;
    this.closed = true;
    this.silence();
    for (const track of this.microphone?.getTracks() ?? []) track.stop();
    void this.audio.close();
    this.socket.close();
    this.on.ended(lost);
  }
}
