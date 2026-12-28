import type { BlockInfo } from '@blueoffice/platform';

/**
 * Names of the blocks of the shipped library (`bo_engine::blocks::library`) in the language of
 * the interface: the library file keeps one name per block, which F3 and the file use; menus
 * show the translation (`blocks.builtin.<key>.name` / `.description`).
 */
export const BUILTIN_BLOCK_KEYS: Readonly<Record<string, string>> = {
  'Bìa – Đường kẻ đậm': 'coverRule',
  'Bìa – Khung giữa': 'coverFrame',
  'Bìa – Tối giản': 'coverPlain',
  'Đầu trang – Trống': 'headerBlank',
  'Chân trang – Trống': 'footerBlank',
  'Đầu trang – Ba cột': 'headerThree',
  'Đầu trang – Tên tài liệu': 'headerTitle',
  'Đầu trang – Cơ quan và ngày': 'headerOrgDate',
  'Đầu trang – Dải nền': 'headerBand',
  'Chân trang – Ba cột': 'footerThree',
  'Chân trang – Tên tài liệu và số trang': 'footerTitlePage',
  'Chân trang – Lưu hành nội bộ': 'footerInternal',
  'Chân trang – Thông tin liên hệ': 'footerContact',
  'Số trang – Dưới giữa': 'pageBottomCenter',
  'Số trang – Dưới phải': 'pageBottomRight',
  'Số trang – Trang X / Y': 'pageOfPages',
  'Số trang – Gạch hai bên': 'pageDashes',
  'Số trang – Trên giữa': 'pageTopCenter',
  'Số trang – Trên phải': 'pageTopRight',
  'Số trang – Dưới trái': 'pageBottomLeft',
  'Số trang – Trên trái': 'pageTopLeft',
  'Số trang – Lề trái': 'pageMarginLeft',
  'Số trang – Lề phải': 'pageMarginRight',
  'Trích dẫn – Khung viền': 'quoteFrame',
  'Trích dẫn – Nền nhạt': 'quoteTint',
  'Trích dẫn – Dải ngang': 'quoteBand',
  'Lịch tháng': 'tableCalendar',
  'Bảng – Ma trận': 'tableMatrix',
  'Bảng – Có tiêu đề phụ': 'tableSubheads',
  'Bảng – Số liệu theo quý': 'tableQuarters',
  'Bảng – Danh sách': 'tableList',
  'Bảng – Lịch công tác': 'tableSchedule',
  'Nơi nhận': 'adminRecipients',
  'Chữ ký': 'adminSignature',
  'Nơi nhận và chữ ký': 'adminClosing',
  'Quốc hiệu': 'adminHeading',
  'Kính gửi': 'adminTo',
  'Căn cứ': 'adminBasis',
};

type T = (key: string) => string;

function keyOf(b: Pick<BlockInfo, 'store' | 'name'>): string | undefined {
  return b.store === 'builtin' ? BUILTIN_BLOCK_KEYS[b.name] : undefined;
}

/** The name of a block as menus show it. */
export function blockLabel(b: Pick<BlockInfo, 'store' | 'name'>, t: T): string {
  const k = keyOf(b);
  return k ? t(`blocks.builtin.${k}.name`) : b.name;
}

/** The description of a block as menus show it. */
export function blockDescription(
  b: Pick<BlockInfo, 'store' | 'name' | 'description'>,
  t: T,
): string {
  const k = keyOf(b);
  return k ? t(`blocks.builtin.${k}.description`) : b.description;
}

/** The library's category of administrative snippets. */
export const ADMIN_CATEGORY = 'Văn bản hành chính';

/** The name of a category as menus show it (only the library's own is translated). */
export function categoryLabel(b: Pick<BlockInfo, 'store' | 'category'>, t: T): string {
  return b.store === 'builtin' && b.category === ADMIN_CATEGORY
    ? t('blocks.adminCategory')
    : b.category;
}
