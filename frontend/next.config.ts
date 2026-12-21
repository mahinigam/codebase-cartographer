import type { NextConfig } from "next";

const isDesktop = process.env.CARTOGRAPHER_DESKTOP === "1";
const apiBaseUrl = process.env.API_BASE_URL ?? "http://localhost:8000";

const nextConfig: NextConfig = isDesktop
  ? {
      output: "export",
      images: { unoptimized: true },
    }
  : {
      allowedDevOrigins: ["127.0.0.1"],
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
