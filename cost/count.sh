#!/bin/sh
# Cargo's RUSTC_WORKSPACE_WRAPPER for tests/compile_time.rs: cachegrind counts what rustc does for
# each example, and its output is called after the example.
previous=
for argument in "$@"; do
    [ "$previous" = --crate-name ] && crate=$argument
    previous=$argument
done
case ${crate-} in
plain | newtype | typed)
    exec valgrind --quiet --tool=cachegrind --cache-sim=no --trace-children=yes \
        --cachegrind-out-file="$COST_OUT/$crate" "$@"
    ;;
esac
exec "$@"
