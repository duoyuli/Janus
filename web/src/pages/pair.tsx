// Pairing: the Mac app's QR code opens `/pair/<code>`; the page trades the code for this
// browser's device cookie (`POST /api/devices/claim`). Until then every request answers 401 and
// the page says how to pair. See docs/decisions/20261126-lan_access_pairing.md.

import { useEffect, useState } from "preact/hooks";
import { post, unpaired } from "../lib/api.ts";
import { t } from "../lib/i18n.ts";
import { follow } from "../lib/live.ts";
import { go } from "../lib/router.ts";

/** This browser's name in the Mac app's list of devices, e.g. 「iPhone · Safari」. */
function deviceName(): string {
  const ua = navigator.userAgent;
  const device = /iPhone/.test(ua) ? "iPhone" : /iPad/.test(ua) ? "iPad" : /Android/.test(ua) ? "Android" : /Mac OS X/.test(ua) ? "Mac" : /Windows/.test(ua) ? "Windows" : "";
  const browser = /Edg\//.test(ua) ? "Edge" : /Firefox\//.test(ua) ? "Firefox" : /Chrome\/|CriOS\//.test(ua) ? "Chrome" : /Safari\//.test(ua) ? "Safari" : "";
  return [device, browser].filter(Boolean).join(" · ");
}

export function Pair({ code }: { code: string }) {
  const [error, setError] = useState("");
  useEffect(() => {
    post("/api/devices/claim", { code, name: deviceName() }).then(
      () => {
        unpaired.value = false;
        follow();
        go("/", true);
      },
      (e: Error) => setError(e.message),
    );
  }, [code]);
  return <p class="empty">{error || t`正在配对…`}</p>;
}

export function Unpaired() {
  return (
    <div class="empty">
      <h1>{t`这个浏览器还没有和 Janus 配对`}</h1>
      <p>{t`请在 Mac 上的 Janus 设置 › 手机访问 扫码配对`}</p>
    </div>
  );
}
