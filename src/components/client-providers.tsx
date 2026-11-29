import { MotionConfig } from "motion/react";
import { CustomThemeProvider } from "@/components/theme-provider";
import { Toaster } from "@/components/ui/sonner";
import { TooltipProvider } from "@/components/ui/tooltip";
import { InputModalityProvider } from "@/hooks/use-input-modality";

export function ClientProviders({ children }: { children: React.ReactNode }) {
  return (
    <CustomThemeProvider>
      <MotionConfig reducedMotion="user">
        <InputModalityProvider>
          <TooltipProvider>{children}</TooltipProvider>
          <Toaster />
        </InputModalityProvider>
      </MotionConfig>
    </CustomThemeProvider>
  );
}
