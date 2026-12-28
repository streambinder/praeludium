import { useMutation } from "@tanstack/react-query";
import { Check, Mic, Square, Trash2 } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";

import { postRecordingMutation } from "@/client/@tanstack/react-query.gen";
import type { Recording } from "@/client/types.gen";
import { errorMessage, useLang } from "@/components/shared";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";
import { fmtClock } from "@/lib/timer";

type RecError = "unsupported" | "denied" | "missing" | null;

function todayIso(): string {
  const now = new Date();
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

/**
 * One-take microphone recorder for a piece: capture with a
 * live level meter, playback before save, multipart upload
 * through the generated client. Permission and device
 * failures stay inline as states; the record button remains
 * as the retry.
 */
export function Recorder({
  pieceId,
  takenOn,
  mockItemId,
  onUploaded,
}: {
  pieceId: number;
  takenOn?: string;
  mockItemId?: number;
  onUploaded?: (recording: Recording) => void;
}) {
  useLang();
  const supported =
    typeof MediaRecorder !== "undefined" &&
    typeof navigator !== "undefined" &&
    !!navigator.mediaDevices?.getUserMedia;
  const [recording, setRecording] = useState(false);
  const [elapsedSec, setElapsedSec] = useState(0);
  const [level, setLevel] = useState(0);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const [error, setError] = useState<RecError>(
    supported ? null : "unsupported",
  );
  const [saved, setSaved] = useState(false);

  const streamRef = useRef<MediaStream | null>(null);
  const recorderRef = useRef<MediaRecorder | null>(null);
  const chunksRef = useRef<Blob[]>([]);
  const blobRef = useRef<Blob | null>(null);
  const durationRef = useRef(0);
  const startedAtRef = useRef(0);
  const tickRef = useRef<number | null>(null);
  const meterRef = useRef<number | null>(null);
  const audioCtxRef = useRef<AudioContext | null>(null);
  const previewUrlRef = useRef<string | null>(null);
  const pieceRef = useRef(pieceId);

  const upload = useMutation(postRecordingMutation());

  const stopMeter = useCallback(() => {
    if (meterRef.current !== null) window.clearInterval(meterRef.current);
    meterRef.current = null;
    if (audioCtxRef.current) void audioCtxRef.current.close().catch(() => {});
    audioCtxRef.current = null;
    setLevel(0);
  }, []);

  const stopStream = useCallback(() => {
    streamRef.current?.getTracks().forEach((track) => {
      track.stop();
    });
    streamRef.current = null;
  }, []);

  const clearTick = useCallback(() => {
    if (tickRef.current !== null) window.clearInterval(tickRef.current);
    tickRef.current = null;
  }, []);

  const { reset: resetUpload } = upload;
  const discard = useCallback(() => {
    blobRef.current = null;
    durationRef.current = 0;
    if (previewUrlRef.current) URL.revokeObjectURL(previewUrlRef.current);
    previewUrlRef.current = null;
    setPreviewUrl(null);
    setElapsedSec(0);
    setSaved(false);
    resetUpload();
  }, [resetUpload]);

  // A take belongs to the piece it was recorded for: changing
  // the piece (choice cluster) drops the pending take.
  useEffect(() => {
    if (pieceRef.current === pieceId) return;
    pieceRef.current = pieceId;
    if (recorderRef.current && recorderRef.current.state !== "inactive") {
      recorderRef.current.onstop = null;
      recorderRef.current.stop();
    }
    clearTick();
    stopMeter();
    stopStream();
    setRecording(false);
    discard();
  }, [pieceId, clearTick, stopMeter, stopStream, discard]);

  useEffect(
    () => () => {
      if (recorderRef.current && recorderRef.current.state !== "inactive") {
        recorderRef.current.onstop = null;
        recorderRef.current.stop();
      }
      clearTick();
      stopMeter();
      stopStream();
      if (previewUrlRef.current) URL.revokeObjectURL(previewUrlRef.current);
    },
    [clearTick, stopMeter, stopStream],
  );

  function startMeter(stream: MediaStream) {
    try {
      const AC =
        window.AudioContext ||
        (window as unknown as { webkitAudioContext?: typeof AudioContext })
          .webkitAudioContext;
      if (!AC) return;
      const ctx = new AC();
      audioCtxRef.current = ctx;
      if (ctx.state === "suspended") void ctx.resume();
      const analyser = ctx.createAnalyser();
      analyser.fftSize = 2048;
      ctx.createMediaStreamSource(stream).connect(analyser);
      const data = new Uint8Array(analyser.fftSize);
      meterRef.current = window.setInterval(() => {
        analyser.getByteTimeDomainData(data);
        let peak = 0;
        for (const value of data) {
          const v = Math.abs(value - 128) / 128;
          if (v > peak) peak = v;
        }
        setLevel(Math.min(100, Math.round(peak * 100)));
      }, 100);
    } catch {
      stopMeter();
    }
  }

  async function start() {
    if (!supported) {
      setError("unsupported");
      return;
    }
    discard();
    setError(null);
    let stream: MediaStream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch (err) {
      const name = err instanceof DOMException ? err.name : "";
      setError(
        name === "NotFoundError" || name === "OverconstrainedError"
          ? "missing"
          : name === "NotAllowedError" || name === "SecurityError"
            ? "denied"
            : "unsupported",
      );
      return;
    }
    streamRef.current = stream;
    chunksRef.current = [];
    const recorder = new MediaRecorder(stream);
    recorderRef.current = recorder;
    recorder.ondataavailable = (event) => {
      if (event.data.size > 0) chunksRef.current.push(event.data);
    };
    recorder.onstop = () => {
      durationRef.current = Math.max(
        1,
        Math.round((Date.now() - startedAtRef.current) / 1000),
      );
      const blob = new Blob(chunksRef.current, {
        type: recorder.mimeType || "audio/webm",
      });
      blobRef.current = blob;
      const url = URL.createObjectURL(blob);
      previewUrlRef.current = url;
      setPreviewUrl(url);
      setElapsedSec(durationRef.current);
      clearTick();
      stopMeter();
      stopStream();
      setRecording(false);
    };
    recorder.start(250);
    startedAtRef.current = Date.now();
    setElapsedSec(0);
    setRecording(true);
    startMeter(stream);
    tickRef.current = window.setInterval(() => {
      setElapsedSec(Math.floor((Date.now() - startedAtRef.current) / 1000));
    }, 250);
  }

  function stop() {
    if (recorderRef.current && recorderRef.current.state !== "inactive") {
      recorderRef.current.stop();
    }
  }

  async function save() {
    const blob = blobRef.current;
    if (!blob) return;
    try {
      const recording = await upload.mutateAsync({
        path: { id: pieceId },
        body: {
          audio: new File([blob], "take", { type: blob.type }),
          taken_on: takenOn ?? todayIso(),
          duration_sec: String(durationRef.current),
          mock_item_id:
            mockItemId !== undefined ? String(mockItemId) : undefined,
        },
      });
      discard();
      setSaved(true);
      onUploaded?.(recording);
    } catch {
      // The mutation error renders below; the take stays for retry.
    }
  }

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-3">
        {recording ? (
          <Button type="button" variant="secondary" onClick={stop}>
            <Square />
            {t("rec.stop")}
          </Button>
        ) : (
          <Button
            type="button"
            onClick={() => void start()}
            disabled={!supported || upload.isPending}
          >
            <Mic />
            {t("rec.record")}
          </Button>
        )}
        <span className="flex items-center gap-2 text-sm tabular-nums text-muted-foreground">
          {recording ? (
            <span
              aria-hidden="true"
              className="h-2.5 w-2.5 animate-pulse rounded-full bg-destructive"
            />
          ) : null}
          {fmtClock(elapsedSec * 1000)}
        </span>
        {recording ? (
          <span
            aria-hidden="true"
            className="h-2 min-w-20 flex-1 overflow-hidden rounded-full bg-secondary"
          >
            <span
              className="block h-full bg-primary transition-[width] duration-100"
              style={{ width: `${level}%` }}
            />
          </span>
        ) : null}
        {saved ? (
          <span className="flex items-center gap-1 text-sm text-muted-foreground">
            <Check className="h-4 w-4" />
            {t("js.saved")}
          </span>
        ) : null}
      </div>

      {error ? (
        <p
          role="alert"
          data-rec-error={error}
          className="text-sm text-muted-foreground"
        >
          {t(`rec.${error}`)}
        </p>
      ) : null}

      {previewUrl ? (
        <>
          {/* biome-ignore lint/a11y/useMediaCaption: a user take has no caption track */}
          <audio controls src={previewUrl} className="w-full" />
          <div className="flex flex-wrap gap-2">
            <Button
              type="button"
              onClick={() => void save()}
              disabled={upload.isPending}
              aria-busy={upload.isPending}
            >
              {t("rec.save")}
              {upload.isPending ? "…" : null}
            </Button>
            <Button
              type="button"
              variant="secondary"
              onClick={discard}
              disabled={upload.isPending}
            >
              <Trash2 />
              {t("rec.discard")}
            </Button>
          </div>
        </>
      ) : null}

      {upload.isError ? (
        <p role="alert" className="text-sm text-destructive">
          {errorMessage(upload.error)} — {t("js.error_retry")}
        </p>
      ) : null}
    </div>
  );
}
