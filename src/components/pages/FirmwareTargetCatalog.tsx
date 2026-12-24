import { useEffect, useState } from "react";
import { isTauriRuntime } from "../../lib/device";
import { firmwareApi, type FirmwareFamily } from "../../lib/firmware";

export function FirmwareTargetCatalog({ detectedId }: { detectedId?: number }) {
  const [families, setFamilies] = useState<FirmwareFamily[]>([]);
  const [error, setError] = useState("");
  const desktop = isTauriRuntime();

  useEffect(() => {
    if (!desktop) return;
    let disposed = false;
    void firmwareApi.targetFamilies()
      .then((list) => { if (!disposed) setFamilies(list); })
      .catch((reason: unknown) => { if (!disposed) setError(reason instanceof Error ? reason.message : String(reason)); });
    return () => { disposed = true; };
  }, [desktop]);

  if (!desktop) return <p className="wl1-fw-hint">支持 STM32F0、F1、F2、F3、F4、F7、G0、G4 和 L4 的部分型号。完整列表可在桌面应用查看。</p>;
  if (error) return <p className="wl1-fw-error" role="alert">无法获取支持列表，{error}</p>;
  return (
    <details className="wl1-fw-catalog">
      <summary>支持的 STM32 系列与容量{families.length > 0 && `（${families.length} 个器件 ID）`}</summary>
      <p>按内核、器件 ID 和实测容量匹配烧录算法。同一 ID 可能对应多个型号，无法据此确定完整料号或封装。</p>
      <div>
        <table aria-label="支持的芯片列表">
          <thead><tr><th>系列</th><th>器件 ID</th><th>容量 (KiB)</th></tr></thead>
          <tbody>{families.map(({ name, deviceId, capacitiesKib }) => (
            <tr key={deviceId} aria-current={deviceId === detectedId ? "true" : undefined}>
              <th scope="row">{name}</th>
              <td><code>0x{deviceId.toString(16).toUpperCase()}</code></td>
              <td>{capacitiesKib.join(" / ")}</td>
            </tr>
          ))}</tbody>
        </table>
      </div>
    </details>
  );
}
