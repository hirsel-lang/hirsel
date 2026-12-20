#!/usr/bin/env bash
set -euo pipefail
stage=$1
shift
native=tools/hirsel-ci/native
(
    cd "$stage/work"
    perl -e '
      use strict;
      my $std = shift;
      sub contents { open my $f, "<", $_[0] or die "$_[0]: $!"; local $/; return scalar <$f> }
      print pack("Q<", -s $std), contents($std);
      for my $p (sort @ARGV) { next if $p =~ m{(?:^ci/laws|_law)\.hirsel$}; print pack("V/a*V/a*", $p, contents($p)) }
    ' "$(dirname "$HIRSEL")/toolchain/std@1.capture" hirsel.hcfg hirsel.lock {ci,source}/{hirsel.hcfg,*.hirsel} >../package
)
for target; do
    d=$PWD/target/hirsel-ci/$target
    mkdir -p "$d"
    "$stage/compiler/emit" "$target" <"$stage/package" >"$d/program"
    bash "$native/policy.sh" "$d" >"$d/profiles.hirsel"
    bash "$native/link.sh" "$target" "$d"
done
