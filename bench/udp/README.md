# UDP bursts

The existing `receive_mode.py` compares receive shapes. The `tick_burst.py`
gate checks scheduled delivery and kernel drops from 254 clients.

The same release load binary also accepts `load burst PORT` and
`load burst-stamped PORT` on an unused granted loopback port. These modes
are self-paced. Each of 512 bursts sends 32 datagrams of 200 bytes in one
call, then hands the receive socket to a fresh task and joins it. Each
sequence number must occur exactly once in its burst. The stamped case
requires a positive software RX timestamp on every packet. Kernel realtime
values are never subtracted from the monotonic clock.

`BURST bursts width span_ns send_p99_ns handover_p99_ns delivery_p99_ns`
reports nearest ranks per burst. Send ends at local acceptance. Handover
runs from send return through receiver task entry. Delivery runs from send
entry to the final successful receive, including the handover. The span
also includes verification and joins. Divide the delivered count by that
span for throughput. Loopback delivery does not establish remote delivery,
hardware timestamps, transmit acknowledgements or live connection migration.
