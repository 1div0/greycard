# §871. The generative remove on any unified memory

An integrated card shares the machine's memory with everything else,
and §826 gave the generative remove a room to fit on a Mac for that
reason. Off a Mac, an integrated card was read as unified and then
sized from the whole machine and given none of §826's care: the room,
the shelf counting the remove, and the give-back were Apple's alone.
On a Linux laptop with an AMD 780M and about 29 GiB a Best fill and
then a Fast one ran the machine out of memory (issue 450).

**The share.** Off a Mac, a unified machine's remove is sized from
half the machine (`ram::UNIFIED_SHARE`): Windows caps a card's shared
memory at half, and Linux's TTM pins no more than half by default.
The half is compared unrounded, so a machine reporting under 30 GiB
runs one session at a time, and one of 30 keeps the UNet with the
decoder in tiles. A Mac's sizing and a discrete card's are unchanged.

**Pressure is read at each fill.** The way is sized once from the
half; what the system can give now, less 2 GiB (`UNIFIED_KEEP`), caps
each fill's fit (`ram::unified_room`). A busy moment at the first fill
no longer decides the session.

**Nothing opened ahead beside another.** Choosing Fast after a Best
fill opened Fast's UNet at once, beside the buffers ONNX Runtime keeps
for a dropped session while any other WebGPU session lives. On
unified memory the UNet is not opened ahead while one for another
sampler or size is held, lent, or opening; the fill's own fit opens
it.

**Letting go first.** Where the last removal's leftovers and the next
one's peak pass the room, and another session keeps the runtime's
context alive, every WebGPU session is let go before the removal: the
worker's other model sets too, lent to the fill round for that, and
the thumbnails' reducer's by a flag read without its lock, so a
reduce under way neither loses a session nor counts as holding one.
The sessions come back when next asked. A change of size by the same
sampler counts the last peak less the UNet's weights, on the reading
that the runtime reuses those buffers; if that is wrong the cost is
swap on a 30 GiB machine, not a kill. It is not measured yet.

**On a Mac too.** The let-go and the not-opening-ahead run on Apple's
unified memory as well, the direction that only spends less.

**Not tried on the hardware.** No 780M or Iris run, and Windows'
shared cap is by its documentation. The `GREYCARD_REMOVE_*` overrides
still win. The render gate's and a merge's own models are not reached
by the let-go.
