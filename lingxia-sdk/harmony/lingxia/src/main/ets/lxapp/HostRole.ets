import { themeRole } from 'liblingxia.so';

const REVISION_KEY = 'lxHostRoles';

/** A role of the host's theme as `#rrggbb` or `#aarrggbb`; empty when the product ships no theme. */
export function hostRole(role: string, dark: boolean): string {
  return appRole('', role, dark);
}

/** [hostRole] of the theme an lxapp renders with. */
export function appRole(appId: string, role: string, dark: boolean): string {
  try {
    return themeRole(appId, role, dark);
  } catch (_error) {
    // Runtime not up yet.
    return '';
  }
}

/** Counts the changes of the host's theme and contrast. */
export function hostRolesRevision(): number {
  return AppStorage.get<number>(REVISION_KEY) ?? 0;
}

/** The host's theme or the contrast changed: chrome holding `@StorageProp('lxHostRoles')` builds again. */
export function hostRolesChanged(): void {
  AppStorage.setOrCreate<number>(REVISION_KEY, hostRolesRevision() + 1);
}

/** A chrome palette from the host's roles, or its fixed light and dark sets when the product ships no theme. */
export class HostPalette<T> {
  private light: T;
  private dark: T;
  private fromRoles: (role: (name: string) => string) => T;
  private held: Map<boolean, T> = new Map();
  private heldAt: number = -1;

  constructor(light: T, dark: T, fromRoles: (role: (name: string) => string) => T) {
    this.light = light;
    this.dark = dark;
    this.fromRoles = fromRoles;
  }

  /** The palette as of `revision`; a component passes its `@StorageProp('lxHostRoles')`. */
  of(dark: boolean, revision: number): T {
    if (this.heldAt !== revision) {
      this.held.clear();
      this.heldAt = revision;
    }
    const held: T | undefined = this.held.get(dark);
    if (held !== undefined) {
      return held;
    }
    if (hostRole('surface', dark).length === 0) {
      return dark ? this.dark : this.light;
    }
    const made: T = this.fromRoles((name: string): string => hostRole(name, dark));
    this.held.set(dark, made);
    return made;
  }
}
