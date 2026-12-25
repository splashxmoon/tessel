import { SegmentedControl } from "@/components/ui/segmented-control";
import { DropdownMenu } from "@/components/ui/dropdown-menu";
import { IconButton } from "@/components/ui/icon-button";
import { Icons } from "@/components/icons";
import { useGuide } from "@/guide/store";
import { TESTS, type TestId } from "@/lib/sim";

const FEW: TestId[] = ["stress", "motion", "flow"];
/** The switch between the tests, at the top of the side panel. The simple layout keeps the ones few people need behind a button. */
export function TestHead({ at, onTest }: { at: TestId; onTest: (t: TestId) => void }) {
  const simple = useGuide().layout === "simple", on = TESTS.filter((t) => !simple || FEW.includes(t.id) || t.id === at), rest = TESTS.filter((t) => !on.includes(t));
  return (
    <header className="panel-head" data-tauri-drag-region="deep">
      <SegmentedControl aria-label="Simulation" size="sm" fullWidth value={at} onChange={onTest} options={on.map((t) => ({ value: t.id, label: t.label, hint: t.about }))} />
      {rest.length > 0 && <DropdownMenu aria-label="More tests" align="end" width={260} items={rest.map((t) => ({ label: t.label, description: t.about, onSelect: () => onTest(t.id) }))} trigger={({ toggle, triggerProps }) => <IconButton icon={Icons.more} label="More tests" size="sm" {...triggerProps} onClick={toggle} />} />}
    </header>
  );
}
