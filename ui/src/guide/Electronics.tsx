import "../board/board.css";
import { Button } from "@/components/ui/button";
import { Dialog } from "@/components/ui/dialog";

/** What a person needs to know to get from an idea to a board, and what to be careful with. */
export function ElectronicsGuide({ open, onClose }: { open: boolean; onClose: () => void }) {
  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} size="md" title="From a circuit to a board" description="The five pages, in the order most people use them." footer={<Button onClick={onClose}>Done</Button>}>
      <div className="board-guide">
        <section><h3>1. Diagram</h3><p>Put down the parts and join their pins. All pins joined together are one net. Give nets names you will recognise, such as VCC, GND or OUT.</p></section>
        <section><h3>2. Board</h3><p>Give the board a size and place the parts: connectors at the edge first, then the chips, each with its small capacitor beside it. Tracks can be drawn by hand or by Tessel. A part you hold in place is never moved for you.</p></section>
        <section><h3>3. Test</h3><p>See the voltages and currents before you pay for anything. It uses simple models of the parts, so it shows whether the idea is right, not the last percent.</p></section>
        <section><h3>4. 3D</h3><p>See the finished board as a solid, and build a case around it in Design.</p></section>
        <section><h3>5. Make</h3><p>Get the files a board maker asks for, and the list of parts to buy. Look through both before you order.</p></section>
        <section><h3>Habits that save a board</h3>
          <ul>
            <li>Put 100 nF between the supply and ground of every chip, as close as it goes.</li>
            <li>Give every LED a resistor: supply minus the LED's voltage, divided by the current.</li>
            <li>Fill one side with ground copper. It makes most circuits quieter.</li>
            <li>Make power tracks wide. About 0.3 mm carries 1 A on usual copper, 0.8 mm carries 2 A.</li>
            <li>Check the pin numbers of every part against its data sheet. That is the most common mistake.</li>
          </ul>
        </section>
        <section className="care"><h3>Mains and batteries</h3><p>A mistake with mains voltage can kill, and one with charging a battery can start a fire. Have a qualified person check the design and the finished board before you connect it. A clean check in Tessel does not replace that.</p></section>
        <section><h3>With the agent</h3><p>Say what the circuit must do, what feeds it, and how big the board may be. The agent suggests parts, nets and a layout, and you keep all of it, some or none. Undo takes any of it back.</p></section>
      </div>
    </Dialog>
  );
}
