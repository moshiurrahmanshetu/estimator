import type { AreaUnit, ProjectStatus, ProjectType } from './api/types';

/** Scaled minor units (hundredths) -> "1,234.56" (no currency symbol). */
export function formatMinor(minor: number): string {
  const sign = minor < 0 ? '-' : '';
  const abs = Math.abs(minor);
  const intPart = Math.floor(abs / 100);
  const frac = String(abs % 100).padStart(2, '0');
  return `${sign}${intPart.toLocaleString('en-US')}.${frac}`;
}

/** Minor units -> localized currency string, e.g. "৳1,234.56" / "BDT 1,234.56". */
export function formatMoney(minor: number | null, currencyCode: string): string {
  if (minor === null) return '—';
  try {
    return new Intl.NumberFormat('en-US', {
      style: 'currency',
      currency: currencyCode,
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    }).format(minor / 100);
  } catch {
    return `${currencyCode} ${formatMinor(minor)}`;
  }
}

/** Minor units + unit -> "1,200.50 sq ft". */
export function formatArea(minor: number | null, unit: AreaUnit | null): string {
  if (minor === null || unit === null) return '—';
  return `${formatMinor(minor)} ${areaUnitLabel(unit)}`;
}

/** Minor units -> editable decimal string for form inputs. */
export function minorToInput(minor: number | null): string {
  return minor === null ? '' : formatMinor(minor);
}

export function unixToDateInput(unix: number): string {
  return new Date(unix * 1000).toISOString().slice(0, 10);
}

export function projectTypeLabel(t: ProjectType): string {
  switch (t) {
    case 'residential':
      return 'Residential';
    case 'commercial':
      return 'Commercial';
    case 'apartment':
      return 'Apartment';
    case 'industrial':
      return 'Industrial';
    case 'road_highway':
      return 'Road/Highway';
    case 'bridge':
      return 'Bridge';
    case 'boundary_wall':
      return 'Boundary Wall';
    case 'interior':
      return 'Interior';
    case 'other':
      return 'Other';
  }
}

export function projectStatusLabel(s: ProjectStatus): string {
  switch (s) {
    case 'planning':
      return 'Planning';
    case 'estimating':
      return 'Estimating';
    case 'ongoing':
      return 'Ongoing';
    case 'on_hold':
      return 'On Hold';
    case 'completed':
      return 'Completed';
    case 'cancelled':
      return 'Cancelled';
  }
}

export function areaUnitLabel(u: AreaUnit): string {
  return u === 'sq_ft' ? 'sq ft' : 'sq m';
}
