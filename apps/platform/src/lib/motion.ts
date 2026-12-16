// Calm console motion (GSAP). Every effect is short, runs once, and is skipped entirely under
// prefers-reduced-motion, so the end state is always the plain rendered page.
import { gsap } from "gsap";

const EASE = "power3.out";

export const reducedMotion = (): boolean =>
  typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Page entrance: the header and each panel rise in, staggered. */
export function reveal(node: HTMLElement) {
  if (reducedMotion()) return;
  const items = node.querySelectorAll<HTMLElement>("[data-reveal], .panel");
  const tween = gsap.from(items, {
    y: 14,
    opacity: 0,
    duration: 0.5,
    ease: EASE,
    stagger: 0.05,
    clearProps: "transform,opacity",
  });
  return { destroy: () => void tween.kill() };
}

/** Counts a percentage up from 0 the first time it renders; later updates jump straight to the value. */
export function countUp(node: HTMLElement, value: number | null) {
  if (value === null || reducedMotion()) return;
  const state = { v: 0 };
  const tween = gsap.to(state, {
    v: value,
    duration: 0.9,
    ease: "power2.out",
    onUpdate: () => (node.textContent = `${Math.round(state.v)}%`),
  });
  return {
    update(next: number | null) {
      tween.kill();
      node.textContent = next === null ? "No reading" : `${Math.round(next)}%`;
    },
    destroy: () => void tween.kill(),
  };
}

/** Draws an SVG path from its start, once. */
export function drawPath(node: SVGPathElement, delay = 0) {
  if (reducedMotion()) return;
  let tween: gsap.core.Tween | undefined;
  // Measured a frame later: the chart's width (and so the path) settles after the first layout.
  gsap.set(node, { opacity: 0 });
  const frame = requestAnimationFrame(() => {
    const length = node.getTotalLength();
    tween = gsap.fromTo(
      node,
      { opacity: 1, strokeDasharray: length, strokeDashoffset: length },
      { strokeDashoffset: 0, duration: 1.1, delay, ease: "power2.inOut", clearProps: "strokeDasharray,strokeDashoffset,opacity" },
    );
  });
  return {
    destroy() {
      cancelAnimationFrame(frame);
      tween?.kill();
    },
  };
}

/** Fades an element in after a delay (chart end dots, after their line). */
export function popIn(node: Element, delay = 0) {
  if (reducedMotion()) return;
  const tween = gsap.from(node, { opacity: 0, scale: 0.4, transformOrigin: "center", duration: 0.35, delay, ease: "back.out(2)", clearProps: "all" });
  return { destroy: () => void tween.kill() };
}
