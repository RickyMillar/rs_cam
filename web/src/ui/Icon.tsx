import { ICONS, type IconName } from './iconPaths';

export type { IconName };

export function Icon({ name, className = '' }: { name: IconName; className?: string }) {
  return (
    <svg
      className={`i i-${name} ${className}`}
      viewBox="0 0 16 16"
      aria-hidden="true"
      // The paths are constants of this program.
      dangerouslySetInnerHTML={{ __html: ICONS[name] }}
    />
  );
}
