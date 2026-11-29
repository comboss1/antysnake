/** Fallback AntySnake mark (an open ring around an eye), for places without the bitmap logo. */
export const Logo = (props: React.SVGProps<SVGSVGElement>) => (
  <svg
    xmlns="http://www.w3.org/2000/svg"
    role="graphics-symbol img"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    strokeWidth={2.2}
    strokeLinecap="round"
    strokeLinejoin="round"
    {...props}
  >
    <title>AntySnake</title>
    <path d="M20.5 9.2A9 9 0 1 0 21 12h-8" />
    <circle cx={12} cy={12} r={2.3} fill="currentColor" stroke="none" />
  </svg>
);
