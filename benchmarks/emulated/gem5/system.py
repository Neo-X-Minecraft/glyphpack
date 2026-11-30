"""Run one warm encode between gem5 workbegin/workend events on Arm O3."""
import os
import sys
from pathlib import Path
import m5
from m5.objects import (
    AddrRange, DDR3_1600_8x8, L2XBar, MemCtrl, Process, Root, SEWorkload,
    SrcClockDomain, System, SystemXBar, VoltageDomain,
)

sys.path.insert(0, str(Path(os.environ["GEM5_CONFIGS"]) / "common/cores/arm"))
import neoverse_v2

binary, packet, *args = sys.argv[1:]
system = System()
system.clk_domain = SrcClockDomain(clock="2GHz", voltage_domain=VoltageDomain())
system.mem_mode = "timing"
system.mem_ranges = [AddrRange("8GiB")]
system.exit_on_work_items = True
system.cpu = neoverse_v2.NeoverseV2(decoupledFrontEnd=False)
system.cpu.icache = neoverse_v2.L1I()
system.cpu.dcache = neoverse_v2.L1D()
system.l2bus = L2XBar()
system.l2 = neoverse_v2.L2()
system.membus = SystemXBar()
system.cpu.icache_port = system.cpu.icache.cpu_side
system.cpu.dcache_port = system.cpu.dcache.cpu_side
system.cpu.icache.mem_side = system.l2bus.cpu_side_ports
system.cpu.dcache.mem_side = system.l2bus.cpu_side_ports
system.l2bus.mem_side_ports = system.l2.cpu_side
system.l2.mem_side = system.membus.cpu_side_ports
system.cpu.mmu.connectWalkerPorts(system.l2bus.cpu_side_ports, system.l2bus.cpu_side_ports)
system.cpu.createInterruptController()
system.system_port = system.membus.cpu_side_ports
system.mem = MemCtrl(dram=DDR3_1600_8x8(range=system.mem_ranges[0]))
system.mem.port = system.membus.mem_side_ports
system.workload = SEWorkload.init_compatible(binary)
system.cpu.workload = Process(executable=binary, cmd=["glyph-bench", *args], output=packet)
system.cpu.createThreads()
root = Root(full_system=False, system=system)
m5.instantiate()

def expect(cause):
    event = m5.simulate()
    if event.getCause() != cause:
        raise RuntimeError(f"Expected {cause}, saw {event.getCause()} ({event.getCode()})")
    return event

expect("workbegin")
start = m5.curTick()
m5.stats.reset()
expect("workend")
duration = m5.curTick() - start
m5.stats.dump()
print(f"ROI ticks {duration}", flush=True)
exit_event = m5.simulate()
if exit_event.getCode() or not exit_event.getCause().startswith("exiting with last active thread context"):
    raise RuntimeError(f"Unexpected exit {exit_event.getCause()} ({exit_event.getCode()})")
