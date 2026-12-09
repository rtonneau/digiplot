// The Auto-trace worker: its own instance of the binding, off the main thread. It holds no Project:
// each request carries the image bytes and the job (the Figure's state as JSON), and the answer is
// the traced Points as JSON, which the main thread applies as one undoable edit.
import init, { runTraceJob } from "../pkg/digiplot_wasm.js";

export interface TraceRequest {
  id: number;
  image: ArrayBuffer;
  job: string;
}

export type TraceReply = { id: number; ok: true; output: string } | { id: number; ok: false; error: string };

const ready = init();

self.onmessage = async (e: MessageEvent<TraceRequest>) => {
  const { id, image, job } = e.data;
  let reply: TraceReply;
  try {
    await ready;
    reply = { id, ok: true, output: runTraceJob(new Uint8Array(image), job) };
  } catch (err) {
    reply = { id, ok: false, error: String(err instanceof Error ? err.message : err) };
  }
  (self as unknown as { postMessage(m: TraceReply): void }).postMessage(reply);
};
