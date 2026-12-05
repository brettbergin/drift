// The same service from a terminal: `worker <name>`.
import archive, { save as drop } from './lib/archive.js';
import * as notes from './lib/notes';
import { show } from './lib/render';

export function main(): void {
  const name = process.argv[2];
  archive(name, 'kept');
  drop(name);
  notes.save(name);
  console.log(show(name));
}
