/**
 * The line (from 1) of `fn <name>` in rust/tests/cli.rs for every case of the catalogue, by name:
 * found by rsbuild.config.ts when the site is built, so the page doesn't carry the file. The build
 * fails when a case has no line, so every case has one.
 */
declare const TEST_LINES: Record<string, number>;
