// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Thin wrapper: everything is in the library.

fn main() {
    std::process::exit(podcast_generator::launch::main(std::env::args().skip(1)));
}
