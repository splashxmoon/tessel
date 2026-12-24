import { SegmentedControl } from "@/components/ui/segmented-control";
import { TESTS, type TestId } from "@/lib/sim";

/** The switch between the tests, at the top of the side panel. */
export function TestHead({ at, onTest }: { at: TestId; onTest: (t: TestId) => void }) {
  return (
    <header className="panel-head" data-tauri-drag-region="deep">
      <SegmentedControl aria-label="Simulation" size="sm" fullWidth value={at} onChange={onTest} options={TESTS.map((t) => ({ value: t.id, label: t.label, hint: t.about }))} />
    </header>
  );
}
