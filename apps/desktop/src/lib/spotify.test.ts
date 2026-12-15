import { describe, expect, it } from "vitest";
import { validSpotifyId } from "../components/SpotifyPanel";

describe("Spotify", () => {
  it("revisa el Client ID", () => {
    expect(validSpotifyId("0123456789abcdef0123456789ABCDEF")).toBe(true);
    expect(validSpotifyId(" 0123456789abcdef0123456789abcdef ")).toBe(true);
    expect(validSpotifyId("corto")).toBe(false);
    expect(validSpotifyId("0123456789abcdef0123456789abcde-")).toBe(false);
  });
});
