import { Barlow, Barlow_Condensed, Red_Hat_Mono } from "next/font/google";

// The Survey Plate's three families, self-hosted by next/font. globals.css reads the variables.
// Barlow Condensed: display (titles, big figures). Barlow: text and UI. Red Hat Mono: addresses.
export const barlow = Barlow({ subsets: ["latin"], weight: ["400", "500", "600"], variable: "--font-barlow" });
export const barlowCondensed = Barlow_Condensed({ subsets: ["latin"], weight: ["500", "600", "700"], variable: "--font-barlow-condensed" });
export const redHatMono = Red_Hat_Mono({ subsets: ["latin"], variable: "--font-red-hat-mono" });
