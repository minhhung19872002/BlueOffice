// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest';
import { contentXmlToHtml } from '../src/odtToHtml';

const CONTENT = `<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">
  <office:automatic-styles>
    <style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style>
    <style:style style:name="T2" style:family="text"><style:text-properties fo:font-style="italic" style:text-underline-style="solid"/></style:style>
  </office:automatic-styles>
  <office:body><office:text>
    <text:h text:outline-level="2">Title &amp; more</text:h>
    <text:p>A <text:span text:style-name="T1">bold</text:span> and <text:span text:style-name="T2">it</text:span><text:tab/>x<text:s text:c="2"/>y<text:line-break/>z</text:p>
    <text:list><text:list-item><text:p>one</text:p></text:list-item><text:list-item><text:p>two</text:p></text:list-item></text:list>
    <table:table><table:table-row><table:table-cell><text:p>a</text:p></table:table-cell><table:table-cell><text:p>b</text:p></table:table-cell></table:table-row></table:table>
  </office:text></office:body>
</office:document-content>`;

describe('contentXmlToHtml', () => {
  it('keeps headings, run looks, tabs, spaces, breaks, lists and table rows', () => {
    const html = contentXmlToHtml(CONTENT);
    expect(html).toContain('<h2>Title &amp; more</h2>');
    expect(html).toContain('<b>bold</b>');
    expect(html).toContain('<i><u>it</u></i>');
    expect(html).toContain('\tx  y<br>z');
    expect(html).toContain('<ul><li><p>one</p></li><li><p>two</p></li></ul>');
    expect(html).toContain('<table><tr><td>a</td><td>b</td></tr></table>');
  });

  it('an unrelated document gives nothing', () => {
    expect(contentXmlToHtml('<root/>')).toBe('');
  });
});
