# Hardware support

This page lists the USB CAN adapters that darwinCAN drives, how far each has been tested, and what to expect from them.

An adapter counts as **tested** only for what has actually been run against the real device. Everything else is marked untested, however likely it is to work. The dated record behind every statement on this page is [notes/hardware-validation-log.md](notes/hardware-validation-log.md).

## Supported adapters

| Driver | Adapters | Tested on | Status |
|---|---|---|---|
| `peak_fd` | PEAK PCAN-USB FD, PCAN-USB Pro FD, PCAN-USB X6, PCAN-Chip USB | PCAN-USB X6, firmware 3.2.0 | Classic CAN and CAN FD are tested. The other three models are untested. |
| `pcan_usb` | PEAK PCAN-USB (classic CAN, IPEH-002021 and IPEH-002022) | IPEH-002021, hardware revision 86, firmware 8.6.2 | Tested. |
| `kvaser_hydra` | Kvaser adapters with the "hydra" protocol: USBcan Light 4xHS, USBcan Pro 2xHS v2, 4xHS, 5xHS and 5xCAN, Leaf Pro HS v2, Leaf v3, U100, U100P, U100S, Memorator Pro 2xHS v2 and 5xHS, Memorator 2xHS v2, Hybrid CAN/LIN and Hybrid Pro CAN/LIN, BlackBird v2, Mini PCIe 1xCAN, VINING 800 | USBcan Light 4xHS, firmware 3.18.288 | Classic CAN is tested. The other models are untested, and so is CAN FD on those that have it. |

The following are not supported yet: Kvaser's older adapters (Leaf Light, Leaf Light v2 and USBcan II, which speak the "leaf" protocol), gs_usb / candleLight devices, and SLCAN serial adapters. See the [roadmap](roadmap.md).

No driver, kernel extension or root access is needed. macOS lets only one program claim a USB device, so quit other CAN software (PCAN-View, MacCAN-based tools, Kvaser CANlib) before starting the daemon. A web browser that is running opens a newly attached USB device for a moment; the daemon waits up to five seconds for a Kvaser adapter to become free, and says so in its log.

## What each adapter can do

| | PCAN-USB X6 (`peak_fd`) | PCAN-USB (`pcan_usb`) | USBcan Light 4xHS (`kvaser_hydra`) |
|---|---|---|---|
| Classic CAN | Yes | Yes | Yes |
| CAN FD | Yes | No | No |
| Listen-only | Yes | Yes | No |
| Reports each frame sent (transmit confirmation) | Yes | Yes, from hardware revision 41 | Yes |
| Timestamp resolution | 1 µs | 42.7 µs | 102.4 µs |
| Error counters in error frames | Yes | Yes | No (always 0) |
| Unsent frames the daemon lets it hold | 32 | 32 | 32 |
| Channels | 6 | 1 | 4 |

A setting an adapter cannot honor is refused with a message, and the interface stays down. In particular, an adapter without a listen-only mode is never started in a mode where it would acknowledge frames instead.

## What "tested" covers

Each tested adapter has been through the following checks, on a real bus with a second adapter:

| Area | Checks |
|---|---|
| Frames | Standard, extended, remote and empty frames in both directions, compared at both ends |
| Load | Back-to-back floods and soaks with every frame counted (30 minutes at half bus load on the PEAK adapters, over a minute at 80% on the Kvaser): no frame was lost and none arrived out of order |
| Timing | Hardware timestamps compared between adapters; cyclic sending; ISO-TP with STmin measured on the wire |
| Transmit confirmation | A frame is shown as sent only once it has been acknowledged on the bus; frames that are waiting when an interface goes down do not go out later |
| Nobody acknowledging | Error-warning and error-passive are reported; sends are refused once the adapter's buffer is full; traffic resumes when a partner appears |
| Unplugging | The cable is pulled while sending and receiving: programs are told at once, the daemon carries on, and the adapter returns under the same interface names |
| Sleep and wake | Interfaces that were up are restored after the Mac wakes, and programs carry on without a restart |
| Daemon stopped or killed | A daemon that is stopped takes its interfaces off the bus; after a daemon is killed, the next one takes them off |

What was run differs between the adapters:

| Adapter | Bitrates with traffic | Also tested | Not yet tested |
|---|---|---|---|
| PCAN-USB X6 | 125 kbit/s to 1 Mbit/s; CAN FD data at 1 to 8 Mbit/s | Bus-off caused by a short circuit, and recovery from it; CAN FD frames of every length with and without bit rate switching; ISO-TP over CAN FD; J1939 transport; all six connectors | CAN FD against another maker's node; long cables and non-default sample points |
| PCAN-USB | 125 kbit/s to 1 Mbit/s | Bus-off caused by a short circuit, and recovery from it; J1939 transport | Hardware older than revision 41 |
| USBcan Light 4xHS | 250 kbit/s | Two of its own channels on one bus; J1939 transport | Bus-off; other bitrates under traffic (10 kbit/s and 1 Mbit/s are accepted) |

Almost every test so far has had darwinCAN at both ends of the cable, with two different makers' controllers. The exceptions are J1939 and its tools, and one ISO-TP message, which have been run against Linux on one bus. Nothing has been checked against a production ECU.

## Using an adapter

The daemon attaches a supported adapter when it is plugged in and removes it when it is unplugged. An interface starts in the down state: configure it and put it on the bus with `canctl`, as with `ip link` on Linux.

```sh
canctl link show
canctl link set can0 up type can bitrate 500000                         # classic CAN
canctl link set can0 up type can bitrate 500000 dbitrate 2000000 fd on  # CAN FD
canctl link set can0 up type can bitrate 500000 listen-only on          # never transmit or acknowledge
candump -e can0                                                         # -e also shows error frames
canctl link set can0 down
```

**Names.** As on Linux, an adapter is called the first `can<N>` that is free when it is found: adapters present when the daemon starts are taken in the order of their USB ports, and one plugged in later takes the lowest number that is free. A multi-channel adapter's interfaces follow the order of the connectors on its housing. The same adapter can therefore have another number when other adapters are present or when it is plugged in at another moment.

To give an adapter channel a name that it has every time, set one: `canctl link set can0 name chassis`, or `canctl link set can0 name can0` to keep the number it has. The name then follows the adapter to any USB port, and no other interface gets it while the adapter is unplugged. `canctl list` shows which adapter and channel is behind each name, and the names kept for adapters that are not plugged in; `canctl link forget <name>` stops keeping a name. The daemon's log says so when an adapter was not given the lowest number because that name is kept for another.

An adapter is recognized by its serial number. One without a serial number of its own (the classic PCAN-USB) is recognized by the USB port it is in: a name set for it belongs to that port, and in another port the adapter is numbered like any new one. `canctl` says so when such a name is set.

Numbering and kept names have been run with all three tested adapters: the PCAN-USB X6 and the classic PCAN-USB moved between ports and plugged in in either order, and the Kvaser with a name kept across a daemon restart.

**Sleep.** Adapters lose their bus settings when the Mac sleeps. Within about a second of waking, the daemon restores every interface that was up and sends its clients a "restarted" error frame. Frames that were with the adapter when the Mac went to sleep, and frames sent before the interface is restored, are lost. Use `caffeinate -i` to keep the Mac awake while a bus must not be interrupted.

**Bus-off.** A controller driven off the bus by a fault stays off: the interface refuses frames with "is bus-off; take it down and up again" until that is done. There is no automatic restart yet.

**An unacknowledged frame stays with the adapter** and is retried until something acknowledges it. Once the adapter holds 32 such frames, further sends wait up to 500 ms and are then refused with "adapter transmit buffer is full". The same happens to a sender whose frames keep losing arbitration to a flood of higher-priority traffic. Taking the interface down discards what was waiting.

## Timing on real adapters

Frames are timestamped by the adapter and placed on the Mac's clock by the daemon (see [design.md](design.md#timestamps)). The following figures were measured:

| Measure | PCAN-USB X6 | PCAN-USB | USBcan Light 4xHS |
|---|---|---|---|
| Scatter of timestamps on back-to-back frames | 3–6 µs | 17–22 µs | One step of 102.4 µs |
| The same frame stamped by two adapters | Within about 0.1 ms on a busy bus | Within about 0.1 ms on a busy bus | Within 0.1 ms of the X6 |
| ISO-TP gap in excess of STmin (never under it) | 0.2 to 1.4 ms | About 0.4 ms | 0.02 to 0.36 ms |
| Cyclic 10 ms message, spread of intervals | 9.83 to 10.15 ms | 9.86 to 10.18 ms | 9.83 to 10.14 ms |

The following points are worth knowing:

- **STmin is a lower bound that is never undercut.** The next consecutive frame is timed from the adapter's report that the previous one was on the bus, so the gap is longer than STmin by the time that report takes to arrive. An STmin of less than a millisecond gives a gap of about 1.2 ms on the X6.
- **On a quiet bus the X6's timestamps can read up to 1 ms late.** The X6 delivers most messages the greater part of a millisecond after the event, and delivers one quickly only now and then; the daemon places timestamps by the quickest delivery it has seen recently. On a busy bus the timestamps are within about 0.1 ms.
- **The USBcan Light 4xHS stamps in steps of 102.4 µs**, each rounded up to the end of its step. Intervals read from its timestamps are exact only to that step.
- **The USBcan Light 4xHS reports no error counters.** Its error frames say "tx 0 rx 0", so they cannot show whether sending or receiving caused an error state. Linux shows the same for this adapter.
- **A classic PCAN-USB older than hardware revision 41 cannot report frames sent.** With such an adapter, a frame is shown as sent when it is handed to the adapter.

## Known gaps

- Bus-off has not been provoked on the Kvaser adapter, nor on any adapter since the daemon moved to version 0.2 of its USB library.
- The longest run is 30 minutes at half bus load; nothing has run for hours, at full load from several nodes, or with more than two nodes.
- CAN FD has been run only over a short cable between two channels of one adapter.
- J1939 has been run against itself and against Linux's J1939 stack, not against a J1939 device.

The full list, with the details, is under "Open" in the [validation log](notes/hardware-validation-log.md#open).

## Reporting how an adapter behaves

A report on an adapter that is listed as untested, whether it works or fails, is one of the most useful contributions to the project. Open an issue with:

- the adapter's model, hardware revision and firmware version (the daemon prints them when it attaches the adapter, and `canctl list` shows them; both also show the adapter's serial number, which you may leave out);
- the macOS version and whether the Mac is Apple silicon or Intel;
- what the adapter was connected to, and the bitrate;
- what you ran, and the daemon's messages (they are in `~/Library/Logs/darwincand.log` when the daemon runs under the launch agent, and in the terminal otherwise).

To add support for an adapter, see [development.md](development.md#adding-a-hardware-backend).
