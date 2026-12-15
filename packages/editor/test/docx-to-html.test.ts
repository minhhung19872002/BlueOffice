// @vitest-environment happy-dom
import { describe, expect, it } from 'vitest';
import { documentXmlToHtml, headingLevel } from '../src/docxToHtml';

const doc = (body: string) =>
  `<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>${body}<w:sectPr/></w:body></w:document>`;

describe('docx to html', () => {
  it('keeps headings, alignment and run formatting', () => {
    const html = documentXmlToHtml(
      doc(
        '<w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Tiêu đề</w:t></w:r></w:p>' +
          '<w:p><w:pPr><w:jc w:val="center"/></w:pPr>' +
          '<w:r><w:rPr><w:b/><w:color w:val="FF0000"/><w:sz w:val="28"/></w:rPr><w:t xml:space="preserve">Đậm </w:t></w:r>' +
          '<w:r><w:rPr><w:i w:val="0"/><w:u w:val="single"/></w:rPr><w:t>a&lt;b</w:t></w:r>' +
          '<w:r><w:tab/><w:t>x</w:t><w:br/></w:r>' +
          '<w:hyperlink><w:r><w:t>link</w:t></w:r></w:hyperlink>' +
          '<w:del><w:r><w:delText>gone</w:delText></w:r></w:del></w:p>',
      ),
    );
    expect(html).toBe(
      '<h2>Tiêu đề</h2><p style="text-align:center"><b><span style="color:#FF0000;font-size:14pt">Đậm </span></b>' +
        '<u>a&lt;b</u>\tx<br>link</p>',
    );
  });
  it('turns table rows into rows of cells', () => {
    const html = documentXmlToHtml(
      doc(
        '<w:tbl><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl>',
      ),
    );
    expect(html).toBe('<table><tr><td>a</td><td>b</td></tr></table>');
  });
  it('reads heading style ids', () => {
    expect(headingLevel('Heading1')).toBe(1);
    expect(headingLevel('Title')).toBe(1);
    expect(headingLevel('Normal')).toBeNull();
  });
});
