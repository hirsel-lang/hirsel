"""Owner hooks for the two-Hub namespace harness (two_hub.py).

Each owner replaces the body of their hook and deletes its @stub decorator.
A hook that still has @stub makes every observation that depends on it OPEN.
Each hook returns records with the fields observation, kind, outcome, attempt,
grant, host and detail; the harness adds seq, t_ns, phase and source.
two_hub.evaluate defines how decisions and deliveries are judged.
"""

NETWORK, RUNTIME, SR, COMPILER = 'network-4777e', 'runtime-9850', 'sr-30947h', 'compiler'


def stub(source, observations):
    """Mark a hook as not yet supplied by its owner: the harness reports the observations OPEN."""
    def mark(hook):
        hook.stub = dict(source=source, observations=observations)
        return hook
    return mark


@stub(RUNTIME, ['packet_path', 'effects', 'live_withdrawal', 'delayed_delivery_after_withdrawal',
                'surviving_sibling', 'reconnect_refused', 'pre_withdrawal_once', 'receipt_identity'])
def hub_argv(ctx, hub):
    """argv of one synthetic Hub launcher for host `hub` ('hub-a' or 'hub-b'), bound to ctx.hosts[hub]['address']."""
    return None


@stub(RUNTIME, ['packet_path', 'effects', 'live_withdrawal', 'delayed_delivery_after_withdrawal',
                'surviving_sibling', 'reconnect_refused', 'pre_withdrawal_once', 'receipt_identity'])
def client_argv(ctx):
    """argv of the native client in host 'client', which reaches both Hubs only over the switch."""
    return None


@stub(NETWORK, ['packet_path'])
def network(ctx, phase):
    """Route, switch and actual-send records (observation 'packet_path')."""
    return []


@stub(RUNTIME, ['live_withdrawal', 'delayed_delivery_after_withdrawal', 'surviving_sibling'])
def runtime(ctx, phase):
    """Grant records; in phase 'withdraw' withdraw the grant while the session is open and record it."""
    return []


@stub(SR, ['effects', 'delayed_delivery_after_withdrawal', 'surviving_sibling', 'reconnect_refused',
           'pre_withdrawal_once', 'receipt_identity'])
def holder(ctx, phase):
    """Session, work, holder effects, sibling, reconnect attempts and receipt identity."""
    return []


@stub(COMPILER, ['receipt_identity'])
def compiler(ctx, phase):
    """Receipt identity of the kit the Hubs and client run (phase 'collect')."""
    return []


OBSERVERS = [(NETWORK, network), (RUNTIME, runtime), (SR, holder), (COMPILER, compiler)]
