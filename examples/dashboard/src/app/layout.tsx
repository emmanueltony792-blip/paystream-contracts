import type { Metadata } from "next";
import "./globals.css";

export const metadata: Metadata = {
  title: "PayStream Dashboard",
  description: "Reference employer/employee dashboard for the PayStream stream contract.",
};

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    // data-theme is set client-side by the useTheme hook in Dashboard.tsx
    // to avoid a flash of the wrong theme on first paint.
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
