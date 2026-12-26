# 0010 · Keep failures inside the existing lab

The upstream test harness has its own process lifetimes. Berth already
has an isolated Linux network with predictable UDP endpoints and a PID 1
that owns every child. Only that supervisor may install a fault. CLI
requests contain validated node numbers and bounded parameters. There
are no interface, command, arbitrary port, route or firewall parameters.

Use iproute2 tc on the private lo. Exclusive root creation refuses an
existing queue. A two-band prio maps default traffic to the first band.
Flower filters select each directed pair crossing the cut by IPv4 UDP
source and destination port. Only those pairs go through netem with a
1000-packet queue. Delay and random loss use a single-node cut. One
fault at a time avoids ambiguous composition. Installation rolls back
on failure. Heal deletes the owned handle, including queued packets.
Namespace destruction removes everything even on supervisor death.
This assumes trusted local commands leave the private qdisc alone.

Counters measure kernel queue activity. They cannot establish whether
a particular operation succeeded, whether a transport retried it or
whether Freenet has updated its peer table. A peer crash uses a live
Child handle and waits for exit. Restart still requires graph readiness.
