import path from "node:path";
import type { NextConfig } from "next";

const isDesktop = process.env.CARTOGRAPHER_DESKTOP === "1";
const apiBaseUrl = process.env.API_BASE_URL ?? "http://localhost:8000";

// The repo root has a second package-lock.json for the Tauri CLI, so pin the
// Turbopack root to this frontend package to avoid workspace-root inference.
const turbopack = { root: path.resolve(process.cwd()) };

const nextConfig: NextConfig = isDesktop
  ? {
      output: "export",
      images: { unoptimized: true },
      turbopack,
    }
  : {
      allowedDevOrigins: ["127.0.0.1"],
      turbopack,
      async rewrites() {
        return [
          {
            source: "/api/:path*",
            destination: `${apiBaseUrl}/api/:path*`,
          },
        ];
      },
    };

export default nextConfig;
