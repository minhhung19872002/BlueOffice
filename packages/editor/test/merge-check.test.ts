import { describe, expect, it } from 'vitest';
import { fieldInstructions, mergeFieldOf, missingMergeFields } from '../src/MergeCheckDialog';

describe('merge check', () => {
  it('reads simple, complex, split and nested field instructions', () => {
    const xml =
      '<w:fldSimple w:instr=" MERGEFIELD City "/>' +
      '<w:r><w:fldChar w:fldCharType="begin"/></w:r>' +
      '<w:r><w:instrText xml:space="preserve"> MERGEFIELD </w:instrText></w:r>' +
      '<w:r><w:instrText>"First Name"</w:instrText></w:r>' +
      '<w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>«First Name»</w:t></w:r>' +
      '<w:r><w:fldChar w:fldCharType="end"/></w:r>' +
      '<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>IF </w:instrText></w:r>' +
      '<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>MERGEFIELD Zip</w:instrText></w:r>' +
      '<w:r><w:fldChar w:fldCharType="end"/></w:r>' +
      '<w:r><w:instrText> = "" "x" "y"</w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>';
    expect(fieldInstructions(xml)).toEqual([
      ' MERGEFIELD City ',
      ' MERGEFIELD "First Name"',
      'MERGEFIELD Zip',
      'IF  = "" "x" "y"',
    ]);
  });
  it('names the merge field of an instruction', () => {
    expect(mergeFieldOf(' MERGEFIELD City \\* Upper')).toBe('City');
    expect(mergeFieldOf('MERGEFIELD "First Name"')).toBe('First Name');
    expect(mergeFieldOf('PAGE')).toBeNull();
  });
  it('lists the merge fields the source has no column for, ignoring case', () => {
    const ins = ['MERGEFIELD city', 'MERGEFIELD Phone', 'MERGEFIELD Phone', 'PAGE'];
    expect(missingMergeFields(ins, ['Name', 'City'])).toEqual(['Phone']);
  });
});
