export const sourceLabels = { original: '原创', reprint: '转载', translation: '翻译' } as const;
export const licenseTerms = {
  by: '署名',
  'by-sa': '署名—相同方式共享',
  'by-nd': '署名—禁止演绎',
  'by-nc': '署名—非商业性使用',
  'by-nc-sa': '署名—非商业性使用—相同方式共享',
  'by-nc-nd': '署名—非商业性使用—禁止演绎',
} as const;
export const licenseVersions = ['4.0', '3.0', '2.5', '2.0', '1.0'] as const;
export const defaultLicenseCode = 'by-nc-sa';

interface LicenseFields {
  source_kind?: string | null;
  license_code?: string | null;
  license_version?: string | null;
}

export function getSourceKind(post?: LicenseFields) {
  const kind = post?.source_kind;
  return kind === 'reprint' || kind === 'translation' ? kind : 'original';
}

export function getPostLicense(post?: LicenseFields) {
  // Legacy responses predate licensing metadata and describe original articles.
  const legacy = post?.source_kind == null && post?.license_code == null;
  const code = legacy ? defaultLicenseCode : post?.license_code;
  const version = legacy ? licenseVersions[0] : licenseVersions.find(value => value === post?.license_version);
  if (!code || !Object.hasOwn(licenseTerms, code) || !version) return null;
  // Creative Commons published the 1.0 edition of this license under the order ND-NC.
  const deed = code === 'by-nc-nd' && version === '1.0' ? 'by-nd-nc' : code;
  const shortName = `CC ${deed.toUpperCase()}`;
  return {
    code,
    version,
    shortName,
    name: `${shortName} ${version}`,
    terms: deed === 'by-nd-nc' ? '署名—禁止演绎—非商业性使用' : licenseTerms[code as keyof typeof licenseTerms],
    marks: deed.split('-'),
    url: `https://creativecommons.org/licenses/${deed}/${version}/deed.zh-hans`,
  };
}

export function licenseOptionLabel(code: string, version: string) {
  const license = getPostLicense({ license_code: code, license_version: version });
  return license ? `${license.shortName} · ${license.terms}` : '未声明';
}

/** Older servers confirm only the inherited attribution. Leave other choices in the editor's dirty buffer. */
export function confirmLegacyAttribution(savedFields: FormData) {
  const matches = savedFields.get('source_kind') === 'original'
    && savedFields.get('license_code') === defaultLicenseCode
    && savedFields.get('license_version') === licenseVersions[0];
  savedFields.set('source_kind', 'original');
  savedFields.set('license_code', defaultLicenseCode);
  savedFields.set('license_version', licenseVersions[0]);
  for (const name of ['source_author', 'source_title', 'source_url']) savedFields.delete(name);
  return matches;
}
