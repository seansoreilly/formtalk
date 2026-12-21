import type { PDFDocumentProxy, PDFPageProxy } from "pdfjs-dist";
import { GlobalWorkerOptions, getDocument } from "pdfjs-dist";
import workerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import { type CSSProperties, type ReactElement, useEffect, useRef, useState } from "react";
import type { Box, Field } from "./api";
import { Notice } from "./Notice";

GlobalWorkerOptions.workerSrc = workerUrl;

const WIDTH = 900;

interface Props {
  source: string;
  fields: Field[];
  current: string | null;
  /** Hidden once the answers are part of the PDF itself. */
  marks: boolean;
}

/** The form itself, with answers written on it as they are given. */
export function PageView({ source, fields, current, marks }: Props): ReactElement {
  const [pdf, setPdf] = useState<PDFDocumentProxy | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let live = true;
    const task = getDocument({ url: source, standardFontDataUrl: "/pdf-fonts/" });
    setFailed(false);
    task.promise.then(
      (loaded) => live && setPdf(loaded),
      () => live && setFailed(true),
    );
    return () => {
      live = false;
      setPdf(null);
      void task.destroy();
    };
  }, [source]);

  if (failed) return <Notice>This form can't be previewed. You can still fill it in.</Notice>;
  if (!pdf)
    return (
      <p className="p-6 text-muted-foreground" role="status">
        Loading your form…
      </p>
    );
  return (
    <div className="grid gap-4">
      {Array.from({ length: pdf?.numPages ?? 0 }, (_, i) => i + 1).map((number) => (
        <Sheet
          key={`${source}-${number}`}
          pdf={pdf}
          number={number}
          fields={marks ? fields.filter((f) => f.page === number) : []}
          current={current}
        />
      ))}
    </div>
  );
}

interface SheetProps {
  pdf: PDFDocumentProxy | null;
  number: number;
  fields: Field[];
  current: string | null;
}

function Sheet({ pdf, number, fields, current }: SheetProps): ReactElement {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [page, setPage] = useState<PDFPageProxy | null>(null);

  useEffect(() => {
    let live = true;
    pdf?.getPage(number).then(
      (loaded) => live && setPage(loaded),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [pdf, number]);

  const viewport = page?.getViewport({ scale: WIDTH / page.getViewport({ scale: 1 }).width });

  useEffect(() => {
    if (!page || !canvas.current) return;
    const scale = WIDTH / page.getViewport({ scale: 1 }).width;
    const sharp = page.getViewport({ scale: scale * Math.min(window.devicePixelRatio || 1, 2) });
    canvas.current.width = sharp.width;
    canvas.current.height = sharp.height;
    const task = page.render({ canvas: canvas.current, viewport: sharp });
    task.promise.catch(() => undefined);
    return () => task.cancel();
  }, [page]);

  // Positions are percentages, so the marks follow the page at any size.
  const place = (box: Box): CSSProperties => {
    if (!viewport) return {};
    const [ax, ay] = viewport.convertToViewportPoint(box[0], box[1]) as [number, number];
    const [bx, by] = viewport.convertToViewportPoint(box[2], box[3]) as [number, number];
    return {
      left: `${(Math.min(ax, bx) / viewport.width) * 100}%`,
      top: `${(Math.min(ay, by) / viewport.height) * 100}%`,
      width: `${(Math.abs(bx - ax) / viewport.width) * 100}%`,
      height: `${(Math.abs(by - ay) / viewport.height) * 100}%`,
    };
  };

  return (
    <div className="sheet bg-card">
      <canvas
        className="block h-auto w-full"
        ref={canvas}
        role="img"
        aria-label={`Page ${number} of your form`}
      />
      {viewport &&
        fields.map((field) => (
          <Mark key={field.id} field={field} current={field.id === current} place={place} />
        ))}
    </div>
  );
}

interface MarkProps {
  field: Field;
  current: boolean;
  place: (box: Box) => CSSProperties;
}

function Mark({ field, current, place }: MarkProps): ReactElement {
  const element = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const mark = element.current?.getBoundingClientRect();
    const paper = element.current?.closest(".paper");
    if (!current || !mark || !paper) return;
    // Scrolls the form only. On phones it isn't a scroll box, and the question must stay in view.
    const view = paper.getBoundingClientRect();
    const margin = 96;
    if (mark.top < view.top + margin) paper.scrollTop += mark.top - view.top - margin;
    else if (mark.bottom > view.bottom - margin)
      paper.scrollTop += mark.bottom - view.bottom + margin;
  }, [current]);

  const ticked = field.boxes?.find((box) => box.option === field.value);
  const isTick =
    field.type === "yes_no" || (field.type === "choice" && (field.boxes?.length ?? 0) > 0);
  const text = isTick ? (field.value === "Yes" ? "✓" : "") : (field.value ?? "");
  return (
    <div aria-hidden="true">
      <div
        ref={element}
        className={`mark ${current ? "mark-current" : ""} ${field.status === "invalid" ? "mark-invalid" : ""}`}
        style={place(field.bbox)}
      >
        {!ticked && text && <span key={text}>{text}</span>}
      </div>
      {ticked && (
        <div className="mark" style={place(ticked.bbox)}>
          <span>✓</span>
        </div>
      )}
    </div>
  );
}
