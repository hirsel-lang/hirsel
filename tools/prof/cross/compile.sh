#!/usr/bin/env bash
set -euo pipefail
kit=$(realpath "$1")
work=$(realpath "$2")
cd "$(dirname "$0")"
cp -R "$kit/toolchain/compiler" "$work/"
compiler=$work/compiler/hirsel-compiler
chmod u+w "$compiler"/{main,native_object}.hirsel
cp emit.hirsel "$compiler/main.hirsel"
cat arm.hirsel >> "$compiler/native_object.hirsel"
(cd "$work/compiler" && "$kit/hirsel" build hirsel-compiler --frozen -o emit)
cd ../../../core/hosts/prof_image
LC_ALL=C perl -e '
  my $std = shift;
  sub contents { open my $f, "<", $_[0] or die "$_[0]: $!"; local $/; return scalar <$f> }
  print pack("Q<", -s $std), contents($std);
  for my $p (sort @ARGV) { next if $p =~ /_laws[.-]/; print pack("V/a*V/a*", $p, contents($p)) }
' "$kit/toolchain/std@1.capture" hirsel.hdata hirsel.lock *.hirsel > "$work/package"
