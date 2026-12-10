import settings, { Store, readAll } from 'settings';

export function keep(key) {
  const store = new Store();
  return [settings.get(key), readAll(key), store.save(key, 'x')];
}
