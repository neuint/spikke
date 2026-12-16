import { Button, ButtonGroup } from '@ds';
import { colors } from '@ds/tokens';
import { type FC, type PointerEvent, useEffect, useRef, useState } from 'react';
import { MAX_GLOWS_DRAWN, PICK_RADIUS } from '../../constants';
import { DrawingKind, drawingFor } from '../../utils/drawing';
import { glowingNeurons, isGlowing, runsInView } from '../../utils/glow';
import { paintDrawing, paintGlows, paintMoves } from '../../utils/paint';
import {
  type Camera,
  canOrbit,
  initialCamera,
  MAX_ZOOM,
  MIN_ZOOM,
  type NeuronRange,
  panned,
  pickNeuron,
  placeNeuron,
  type ScenePoint,
  zoomed,
  zoomedAt,
} from '../../utils/scene';
import * as styles from './SpaceCanvas.css';
import type { SpaceCanvasProps } from './SpaceCanvas.props';

const FULL_CIRCLE = Math.PI * 2;
/** One list for "nothing is missing", so the drawing isn't redone for a new empty list. */
const NO_RANGES: NeuronRange[] = [];
/** How often the glow is drawn again while it fades: some 15 frames a second. */
const GLOW_FRAME_MS = 66;
/** How long the view must stay still before the page is told what is in it. */
const REPORT_IN_VIEW_MS = 250;

/**
 * The neurons of a space: a cloud while they are too dense to tell apart, and every neuron in
 * view as a dot once zoomed in that far (see `drawingFor`). Drag orbits (in a flat space it moves the picture), Space-drag,
 * Shift-drag or a right-button drag moves the picture, the wheel zooms at the cursor, a click selects.
 * Fit shows the whole space, centred, from the starting angle again.
 * Drawn with the 2D canvas for now; the monitor proposal moves this to WebGPU with cells for
 * spaces too large to draw neuron by neuron.
 */
export const SpaceCanvas: FC<SpaceCanvasProps> = ({
  sizes,
  matrix,
  slice,
  missing = NO_RANGES,
  outputs,
  selected,
  targets,
  onSelect,
  moments,
  onNeuronsInView,
}) => {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const sceneRef = useRef<ScenePoint[]>([]);
  const dragRef = useRef<{ x: number; y: number; moved: boolean; pans: boolean } | null>(null);
  const [camera, setCamera] = useState<Camera>(() => initialCamera(sizes));
  const hoveredRef = useRef(false);
  const spaceRef = useRef(false);
  const [spaceHeld, setSpaceHeld] = useState(false);
  const [now, setNow] = useState(() => Date.now());
  const reportedRef = useRef<string | null>(null);

  // Space held down turns dragging into moving the picture, as in drawing programs. The key is
  // followed on the window, because a canvas doesn't get key events unless it has the focus.
  useEffect(() => {
    const isTyping = (target: EventTarget | null) =>
      target instanceof HTMLElement && target.matches('input, textarea, select, [contenteditable]');
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.code !== 'Space' || isTyping(event.target)) return;
      // Over the canvas, Space must not scroll the page or press a focused button.
      if (hoveredRef.current || dragRef.current) event.preventDefault();
      spaceRef.current = true;
      setSpaceHeld(true);
    };
    const release = () => {
      spaceRef.current = false;
      setSpaceHeld(false);
    };
    const handleKeyUp = (event: KeyboardEvent) => {
      if (event.code === 'Space') release();
    };
    window.addEventListener('keydown', handleKeyDown);
    window.addEventListener('keyup', handleKeyUp);
    // The key-up is lost when the window loses the focus while Space is down.
    window.addEventListener('blur', release);
    return () => {
      window.removeEventListener('keydown', handleKeyDown);
      window.removeEventListener('keyup', handleKeyUp);
      window.removeEventListener('blur', release);
    };
  }, []);

  useEffect(() => {
    setCamera(initialCamera(sizes));
  }, [sizes]);

  // While anything glows the picture is drawn again every `GLOW_FRAME_MS`, so the glow fades;
  // the loop ends once nothing does, and new moments start it again.
  useEffect(() => {
    if (!moments) return;
    let frame = 0;
    let last = Number.NEGATIVE_INFINITY;
    const step = (time: number) => {
      if (time - last >= GLOW_FRAME_MS) {
        last = time;
        const at = Date.now();
        setNow(at);
        if (!isGlowing(moments, at)) return;
      }
      frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [moments]);

  // The page reads the changes of only the neurons in view when the network is too large to
  // read whole: it is told them once the view has been still for a moment, and only when they
  // differ from what it was told last.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !onNeuronsInView) return;
    const timer = setTimeout(() => {
      const width = canvas.clientWidth;
      const height = canvas.clientHeight;
      const drawing = drawingFor(sizes, matrix, slice, camera, width, height);
      const runs =
        drawing.kind === DrawingKind.Neurons
          ? runsInView(drawing.points, { x: width / 2, y: height / 2 })
          : NO_RANGES;
      const key = runs.map(run => `${run.first}-${run.end}`).join(',');
      if (key === reportedRef.current) return;
      reportedRef.current = key;
      onNeuronsInView(runs);
    }, REPORT_IN_VIEW_MS);
    return () => clearTimeout(timer);
  }, [sizes, matrix, slice, camera, onNeuronsInView]);

  useEffect(() => {
    const canvas = canvasRef.current;
    const context = canvas?.getContext('2d');
    if (!canvas || !context) return;
    const ratio = window.devicePixelRatio || 1;
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    canvas.width = Math.round(width * ratio);
    canvas.height = Math.round(height * ratio);
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.clearRect(0, 0, width, height);

    const drawing = drawingFor(sizes, matrix, slice, camera, width, height);
    // A click picks among what is drawn: in a cloud, the neurons it is drawn with.
    sceneRef.current = drawing.points;
    paintDrawing(context, drawing, missing, outputs);
    // The selected neuron and its targets are drawn even when they are off the slice.
    const place = (index: number) => placeNeuron(sizes, matrix, camera, width, height, index);
    if (moments) {
      paintMoves(context, moments.moves, place, now);
      paintGlows(context, glowingNeurons(moments, sizes, slice, now, MAX_GLOWS_DRAWN), place);
    }
    if (selected === null) return;

    const from = place(selected);
    if (!from) return;
    context.strokeStyle = colors.warning;
    context.lineWidth = 1.6;
    for (const target of targets) {
      const to = place(target);
      if (!to) continue;
      context.beginPath();
      context.moveTo(from.x, from.y);
      context.lineTo(to.x, to.y);
      context.stroke();
      context.beginPath();
      context.arc(to.x, to.y, 4, 0, FULL_CIRCLE);
      context.stroke();
    }
    context.fillStyle = colors.warning;
    context.beginPath();
    context.arc(from.x, from.y, 5.5, 0, FULL_CIRCLE);
    context.fill();
  }, [sizes, matrix, slice, missing, outputs, selected, targets, camera, moments, now]);

  // React registers wheel listeners as passive, and a passive listener can't stop the page from
  // scrolling, so this one is added by hand.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const handleWheel = (event: WheelEvent) => {
      event.preventDefault();
      const box = canvas.getBoundingClientRect();
      const atX = event.clientX - box.left - box.width / 2;
      const atY = event.clientY - box.top - box.height / 2;
      // A wheel notch is about 100 units, a trackpad sends many small ones: scale by the amount.
      const factor = Math.exp(-Math.max(-200, Math.min(200, event.deltaY)) * 0.0025);
      setCamera(previous => zoomedAt(previous, factor, atX, atY));
    };
    canvas.addEventListener('wheel', handleWheel, { passive: false });
    return () => canvas.removeEventListener('wheel', handleWheel);
  }, []);

  const handlePointerDown = (event: PointerEvent<HTMLCanvasElement>) => {
    // Space or Shift held, or any button but the left one, moves the picture. So does every drag
    // in a flat space.
    const pans = spaceRef.current || event.shiftKey || event.button !== 0 || !canOrbit(sizes);
    dragRef.current = { x: event.clientX, y: event.clientY, moved: false, pans };
    event.currentTarget.setPointerCapture?.(event.pointerId);
  };

  const handlePointerMove = (event: PointerEvent<HTMLCanvasElement>) => {
    const drag = dragRef.current;
    if (!drag) return;
    const dx = event.clientX - drag.x;
    const dy = event.clientY - drag.y;
    if (Math.abs(dx) + Math.abs(dy) > 3) drag.moved = true;
    drag.x = event.clientX;
    drag.y = event.clientY;
    setCamera(previous =>
      drag.pans
        ? panned(previous, dx, dy)
        : {
            ...previous,
            yaw: previous.yaw + dx * 0.01,
            pitch: Math.max(-1.5, Math.min(1.5, previous.pitch + dy * 0.01)),
          },
    );
  };

  const handlePointerUp = (event: PointerEvent<HTMLCanvasElement>) => {
    const drag = dragRef.current;
    dragRef.current = null;
    if (!drag || drag.moved) return;
    const box = event.currentTarget.getBoundingClientRect();
    onSelect(
      pickNeuron(sceneRef.current, event.clientX - box.left, event.clientY - box.top, PICK_RADIUS),
    );
  };

  return (
    <div className={styles.frame}>
      <div className={styles.toolbar}>
        <ButtonGroup>
          <Button
            size="small"
            aria-label="Zoom in"
            disabled={camera.zoom >= MAX_ZOOM}
            onClick={() => setCamera(previous => zoomed(previous, 1))}>
            +
          </Button>
          <Button
            size="small"
            aria-label="Zoom out"
            disabled={camera.zoom <= MIN_ZOOM}
            onClick={() => setCamera(previous => zoomed(previous, -1))}>
            −
          </Button>
          <Button size="small" onClick={() => setCamera(initialCamera(sizes))}>
            Fit
          </Button>
        </ButtonGroup>
      </div>
      <canvas
        ref={canvasRef}
        className={styles.canvas}
        aria-label="The neurons of the space; drag to orbit, Space-drag to move, wheel to zoom, click to select"
        data-panning={spaceHeld}
        onPointerEnter={() => {
          hoveredRef.current = true;
        }}
        onPointerLeave={() => {
          hoveredRef.current = false;
        }}
        onContextMenu={event => event.preventDefault()}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
      />
    </div>
  );
};
