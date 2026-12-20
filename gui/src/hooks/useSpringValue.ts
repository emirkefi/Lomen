import { useEffect, useRef, useState } from "react";

/**
 * Decoupled 60 FPS spring-physics & easeOutCubic interpolator.
 * Smoothly interpolates telemetry readouts, radial gauges, and fan dials
 * between 500ms-1000ms daemon polling ticks without jitter.
 */
export function useSpringValue(
  target: number,
  options: { stiffness?: number; damping?: number; reduceMotion?: boolean } = {}
): number {
  const { stiffness = 140, damping = 22, reduceMotion = false } = options;
  const [display, setDisplay] = useState<number>(target);
  const stateRef = useRef({ value: target, velocity: 0, target });

  useEffect(() => {
    stateRef.current.target = target;
    if (reduceMotion) {
      stateRef.current.value = target;
      stateRef.current.velocity = 0;
      setDisplay(target);
      return;
    }

    let rafId = 0;
    let lastTime = performance.now();

    const step = (now: number) => {
      const dt = Math.min((now - lastTime) / 1000, 0.05);
      lastTime = now;

      const s = stateRef.current;
      const displacement = s.target - s.value;
      const accel = stiffness * displacement - damping * s.velocity;
      s.velocity += accel * dt;
      s.value += s.velocity * dt;

      if (Math.abs(displacement) < 0.02 && Math.abs(s.velocity) < 0.02) {
        s.value = s.target;
        s.velocity = 0;
        setDisplay(s.value);
        return;
      }

      setDisplay(s.value);
      rafId = requestAnimationFrame(step);
    };

    rafId = requestAnimationFrame(step);
    return () => cancelAnimationFrame(rafId);
  }, [target, stiffness, damping, reduceMotion]);

  return display;
}
