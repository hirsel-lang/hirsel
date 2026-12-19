"""The Buck-built hirsel beside the workers and producers an installation holds."""

load("@root//tools/toolchain-dist:product.bzl", "BUCK_HOST")

def guest_files(guest, target):
    # The guest producer and its inventories, by installed name in libexec/hirsel.
    targets = guest[DefaultInfo].sub_targets
    prefix = "" if target == BUCK_HOST else target + "-"
    pin = targets[prefix + "pin"][DefaultInfo].default_outputs[0]
    return {
        "hirsel-guest": targets[prefix + "hirsel-guest"][DefaultInfo].default_outputs[0],
        "hirsel-guest.manifest": targets[prefix + "guest.manifest"][DefaultInfo].default_outputs[0],
        "hirsel-guest.providers": targets[prefix + "guest.providers"][DefaultInfo].default_outputs[0],
        pin.basename: pin,
    }

def plans_files(plans):
    # The plan programs and their pin, by installed name in libexec/hirsel.
    return {
        "hirsel-plans": plans[DefaultInfo].default_outputs[0],
        "hirsel-plans.pin": plans[DefaultInfo].sub_targets["pin"][DefaultInfo].default_outputs[0],
    }

def os_worker_files(os_worker):
    # The OS compiler worker and its pin, by installed name in libexec/hirsel.
    return {
        "hirsel-os-worker": os_worker[DefaultInfo].default_outputs[0],
        "hirsel-os-worker.pin": os_worker[DefaultInfo].sub_targets["pin"][DefaultInfo].default_outputs[0],
    }

def packed_place_files(packed_place):
    # The packed-place tool and its pin, by installed name in libexec/hirsel.
    return {
        "hirsel-packed-place": packed_place[DefaultInfo].default_outputs[0],
        "hirsel-packed-place.pin": packed_place[DefaultInfo].sub_targets["pin"][DefaultInfo].default_outputs[0],
    }

def _compiler_pair_impl(ctx):
    # A Buck-built hirsel finds its source, guest, and plans workers in
    # libexec/hirsel, as an installation holds them. Content-based paths would
    # put each output in its own directory; configured paths keep them in one,
    # at the depth of a binary's own output, where hirsel's $ORIGIN LLVM rpath
    # resolves.
    outputs = {}
    for name, path, dep in [
        ("hirsel", "hirsel", ctx.attrs.hirsel),
        ("hirsel-read-source", "libexec/hirsel/hirsel-read-source", ctx.attrs.read_source),
    ]:
        out = ctx.actions.declare_output(path, has_content_based_path = False)
        outputs[name] = ctx.actions.copy_file(out, dep[DefaultInfo].default_outputs[0])
    pin = ctx.attrs.read_source[DefaultInfo].sub_targets["pin"][DefaultInfo].default_outputs[0]
    outputs["pin"] = ctx.actions.copy_file(ctx.actions.declare_output(
        "libexec/hirsel/" + pin.basename, has_content_based_path = False), pin)
    for name, path in plans_files(ctx.attrs.plans).items():
        outputs[name] = ctx.actions.copy_file(ctx.actions.declare_output(
            "libexec/hirsel/" + name, has_content_based_path = False), path)
    for name, path in os_worker_files(ctx.attrs.os_worker).items():
        outputs[name] = ctx.actions.copy_file(ctx.actions.declare_output(
            "libexec/hirsel/" + name, has_content_based_path = False), path)
    if ctx.attrs.packed_place:
        for name, path in packed_place_files(ctx.attrs.packed_place).items():
            outputs[name] = ctx.actions.copy_file(ctx.actions.declare_output(
                "libexec/hirsel/" + name, has_content_based_path = False), path)
    if ctx.attrs.guest:
        for name, path in guest_files(ctx.attrs.guest, BUCK_HOST).items():
            key = "guest-pin" if name.endswith(".pin") else name
            outputs[key] = ctx.actions.copy_file(ctx.actions.declare_output(
                "libexec/hirsel/" + name, has_content_based_path = False), path)
    targets = {name: [DefaultInfo(default_output = out)] for name, out in outputs.items()}
    # The installation a consumer of hirsel runs: its libexec files are beside it.
    targets["hirsel"] = [DefaultInfo(default_output = outputs["hirsel"],
                                     other_outputs = [out for name, out in outputs.items() if name != "hirsel"])]
    return [DefaultInfo(default_output = outputs["hirsel"], other_outputs = [out for name, out in outputs.items() if name != "hirsel"],
                        sub_targets = targets)]

hirsel_compiler_pair = rule(
    impl = _compiler_pair_impl,
    attrs = {
        "hirsel": attrs.dep(),
        "read_source": attrs.dep(),
        "plans": attrs.dep(),
        "os_worker": attrs.dep(),
        "packed_place": attrs.option(attrs.dep(), default = None),
        "guest": attrs.option(attrs.dep(), default = None),
    },
)
