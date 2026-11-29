import { AnimatePresence, motion } from "motion/react";
import type { ReactNode } from "react";
import { useMotionAllowed } from "@/hooks/use-motion-allowed";
import { MOTION_DURATION, MOTION_EASE_IN, MOTION_SPRING } from "@/lib/motion";
import { cn } from "@/lib/utils";

/**
 * A page change: the new page rises from the side of the rail it came from
 * while the old one fades. Entering content stays readable from frame one.
 */
export function PageTransition({
  pageKey,
  direction,
  className,
  children,
}: {
  pageKey: string;
  direction: 1 | -1;
  className?: string;
  children: ReactNode;
}) {
  const animate = useMotionAllowed();
  return (
    <AnimatePresence initial={false} mode="popLayout">
      <motion.div
        key={pageKey}
        className={cn(className)}
        initial={animate ? { y: direction * 12, opacity: 0.6 } : false}
        animate={{ y: 0, opacity: 1 }}
        exit={
          animate
            ? { opacity: 0, transition: { duration: MOTION_DURATION.fast, ease: MOTION_EASE_IN } }
            : { opacity: 0, transition: { duration: 0 } }
        }
        transition={MOTION_SPRING.page}
      >
        {children}
      </motion.div>
    </AnimatePresence>
  );
}
