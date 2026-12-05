// What is kept for good, a file each.
import fs from 'fs';

export default function archive(name, text) {
  fs.writeFileSync('/var/archive/' + name, text);
}

export function save(name) {
  fs.unlinkSync('/var/archive/' + name);
}
