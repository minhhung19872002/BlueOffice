//! Hand-written PDF files for the integration tests.

/// A PDF from `(number, body)` pairs, with a correct cross-reference table. Object 1 is the
/// catalog.
pub fn pdf(objs: &[(u32, Vec<u8>)]) -> Vec<u8> {
    pdf_with(objs, "")
}

/// [`pdf`] with more trailer entries.
pub fn pdf_with(objs: &[(u32, Vec<u8>)], trailer: &str) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut rows = Vec::new();
    for (n, body) in objs {
        rows.push((*n, out.len()));
        out.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let at = out.len();
    out.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \n");
    for (n, off) in &rows {
        out.extend_from_slice(format!("{n} 1\n{off:010} 00000 n \n").as_bytes());
    }
    let size = rows.iter().map(|r| r.0).max().unwrap_or(0) + 1;
    out.extend_from_slice(
        format!("trailer\n<</Size {size}/Root 1 0 R{trailer}>>\nstartxref\n{at}\n%%EOF\n")
            .as_bytes(),
    );
    out
}

/// A stream object's body.
pub fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut b = format!("<<{dict}/Length {}>>\nstream\n", data.len()).into_bytes();
    b.extend_from_slice(data);
    b.extend_from_slice(b"\nendstream");
    b
}

/// A Flate stream object's body.
#[allow(dead_code)]
pub fn flate(dict: &str, data: &[u8]) -> Vec<u8> {
    stream(
        &format!("{dict}/Filter/FlateDecode"),
        &miniz_oxide::deflate::compress_to_vec_zlib(data, 6),
    )
}

/// One page (object 3, contents in 4) with `resources` and `content`; more objects from 5.
pub fn page(resources: &str, content: &str, more: Vec<(u32, Vec<u8>)>) -> Vec<u8> {
    page_with("", "", resources, content, more)
}

/// [`page`] with more entries in the catalog and the page.
pub fn page_with(
    catalog: &str,
    page: &str,
    resources: &str,
    content: &str,
    more: Vec<(u32, Vec<u8>)>,
) -> Vec<u8> {
    let mut objs = vec![
        (
            1,
            format!("<</Type/Catalog/Pages 2 0 R{catalog}>>").into_bytes(),
        ),
        (2, b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec()),
        (
            3,
            format!(
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 4 0 R/Resources<<{resources}>>{page}>>"
            )
            .into_bytes(),
        ),
        (4, stream("", content.as_bytes())),
    ];
    objs.extend(more);
    pdf(&objs)
}

/// A three-page file with something in every panel: comments with a pop-up, a reply and keys
/// no reader knows, every kind of form field, coloured bookmarks, two attachments, nested
/// layers, page labels, an article, a structure tree, metadata and an open action.
#[allow(dead_code)]
#[allow(clippy::too_many_lines)]
pub fn panels() -> Vec<u8> {
    let mut o: Vec<(u32, Vec<u8>)> = Vec::new();
    let mut put = |n: u32, s: &str| o.push((n, s.as_bytes().to_vec()));
    put(1, "<</Type/Catalog/Pages 2 0 R/Outlines 20 0 R/AcroForm 30 0 R/OCProperties<</OCGs[50 0 R 51 0 R 52 0 R]/D<</Name(Default)/Order[50 0 R[51 0 R](Group)[52 0 R]]/OFF[52 0 R]/Locked[51 0 R]/AS[<</Event/Print/OCGs[50 0 R]/Category[/Print]>>]>>>>/Names<</EmbeddedFiles 60 0 R/Dests<</Names[(chapter)[4 0 R/XYZ 0 700 0]]>>>>/PageLabels<</Nums[0<</S/r>>1<</S/D/P(A-)>>]>>/Threads[70 0 R]/Metadata 80 0 R/OpenAction[4 0 R/Fit]/StructTreeRoot 90 0 R/MarkInfo<</Marked true>>/Lang(vi-VN)/ViewerPreferences<</DisplayDocTitle true>>/PageMode/UseOutlines/BOTest_Key(kept)/PieceInfo<</Other<</LastModified(D:20260101)/Private 81 0 R>>>>>>");
    put(2, "<</Type/Pages/Kids[3 0 R 6 0 R]/Count 3/MediaBox[0 0 400 500]/Resources<</Font<</F 9 0 R>>/Properties<</L1 50 0 R/L2 51 0 R/L3 52 0 R>>>>>>");
    put(3, "<</Type/Page/Parent 2 0 R/Contents 10 0 R/Annots[40 0 R 41 0 R 42 0 R 31 0 R 32 0 R 33 0 R 34 0 R]/B[71 0 R]/StructParents 0/Tabs/S/BOTest_Page(kept)>>");
    put(
        6,
        "<</Type/Pages/Parent 2 0 R/Kids[4 0 R 5 0 R]/Count 2/Rotate 90>>",
    );
    put(4, "<</Type/Page/Parent 6 0 R/Contents 11 0 R/Annots[43 0 R 35 0 R 36 0 R]/UserUnit 1/Thumb 82 0 R>>");
    put(5, "<</Type/Page/Parent 6 0 R/Contents 12 0 R/CropBox[10 10 390 490]/Rotate 0/Annots[44 0 R]>>");
    put(
        9,
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>",
    );
    o.push((
        10,
        stream(
            "",
            b"/P<</MCID 0>>BDC BT /F 14 Tf 30 460 Td (First page text) Tj ET EMC /OC/L1 BDC 30 400 50 20 re f EMC /OC/L3 BDC 90 400 50 20 re f EMC",
        ),
    ));
    o.push((
        11,
        stream("", b"BT /F 14 Tf 30 460 Td (Second page text) Tj ET /OC/L2 BDC 0 0 1 rg 30 400 50 20 re f EMC"),
    ));
    o.push((
        12,
        flate("", b"BT /F 14 Tf 30 460 Td (Third page text) Tj ET"),
    ));
    let mut put = |n: u32, s: &str| o.push((n, s.as_bytes().to_vec()));
    // Bookmarks.
    put(20, "<</Type/Outlines/First 21 0 R/Last 23 0 R/Count 3>>");
    put(21, "<</Title(One)/Parent 20 0 R/Next 23 0 R/First 22 0 R/Last 22 0 R/Count 1/Dest[3 0 R/XYZ 0 480 1.5]/C[1 0 0]/F 3>>");
    put(22, "<</Title<FEFF1EA41EAE>/Parent 21 0 R/A<</S/GoTo/D(chapter)/Next<</S/URI/URI(https://example.com/)>>>>>>");
    put(
        23,
        "<</Title(Three)/Parent 20 0 R/Prev 21 0 R/A<</S/GoTo/D[5 0 R/FitH 300]>>/BOTest_Key 7>>",
    );
    // Form.
    put(30, "<</Fields[31 0 R 32 0 R 37 0 R 35 0 R 36 0 R]/DA(/Helv 0 Tf 0 g)/DR<</Font<</Helv 9 0 R/F 9 0 R>>>>/CO[31 0 R]/SigFlags 0>>");
    put(31, "<</Type/Annot/Subtype/Widget/FT/Tx/T(name)/TU(Full name)/V(before)/DV(default)/DA(/Helv 10 Tf 0 0 1 rg)/Rect[30 300 200 320]/F 4/P 3 0 R/MaxLen 40/AA<</K<</S/JavaScript/JS(AFNumber_Keystroke\\(2,0,0,0,\"\",true\\);)>>>>/MK<</BC[0 0 0]/BG[1 1 0.8]>>/BOTest_Key(kept)>>");
    put(32, "<</Type/Annot/Subtype/Widget/FT/Btn/T(agree)/V/Off/AS/Off/Rect[30 270 44 284]/F 4/P 3 0 R/AP<</N<</Yes 45 0 R/Off 46 0 R>>/D<</Yes 45 0 R>>>>/MK<</CA(4)>>>>");
    put(33, "<</Type/Annot/Subtype/Widget/Parent 37 0 R/AS/A/Rect[60 270 74 284]/F 4/P 3 0 R/AP<</N<</A 45 0 R/Off 46 0 R>>>>/MK<</CA(l)>>>>");
    put(34, "<</Type/Annot/Subtype/Widget/Parent 37 0 R/AS/Off/Rect[90 270 104 284]/F 4/P 3 0 R/AP<</N<</B 45 0 R/Off 46 0 R>>>>/MK<</CA(l)>>>>");
    put(37, "<</FT/Btn/Ff 49152/T(choice)/V/A/Kids[33 0 R 34 0 R]>>");
    put(35, "<</Type/Annot/Subtype/Widget/FT/Ch/Ff 131072/T(city)/V(hn)/Opt[[(hn)(Ha Noi)][(hue)(Hue)][(sg)(Sai Gon)]]/DA(/Helv 10 Tf 0 g)/Rect[30 200 200 220]/F 4/P 4 0 R>>");
    put(36, "<</Type/Annot/Subtype/Widget/FT/Ch/T(list)/V(b)/I[1]/Opt[(a)(b)(c)]/DA(/Helv 10 Tf 0 g)/Rect[30 100 200 160]/F 4/P 4 0 R>>");
    // Comments.
    put(40, "<</Type/Annot/Subtype/Highlight/Rect[30 455 90 475]/QuadPoints[30 475 90 475 30 455 90 455]/C[1 0.93 0]/CA 0.5/T(An)/Subj(Highlight)/Contents(first)/NM(id-40)/M(D:20260102030405+07'00')/CreationDate(D:20260101)/Popup 41 0 R/F 4/P 3 0 R/RC(<body>first</body>)/BOTest_Key(kept)>>");
    put(
        41,
        "<</Type/Annot/Subtype/Popup/Rect[200 400 380 480]/Parent 40 0 R/Open false>>",
    );
    put(42, "<</Type/Annot/Subtype/Text/Rect[30 455 48 473]/IRT 40 0 R/T(Binh)/Contents<FEFF0074007200EA0020006C1EDD0069>/Name/Comment/F 28/P 3 0 R>>");
    put(43, "<</Type/Annot/Subtype/Link/Rect[30 455 90 475]/Border[0 0 0]/A<</S/URI/URI(https://example.com/a?b=c)>>/P 4 0 R>>");
    put(44, "<</Type/Annot/Subtype/Ink/Rect[100 100 200 200]/InkList[[100 100 150 200 200 100]]/C[0 0 1]/BS<</W 2/S/D/D[3 2]>>/Contents(drawn)/T(An)/F 4/P 5 0 R>>");
    o.push((
        45,
        stream(
            "/Type/XObject/Subtype/Form/BBox[0 0 14 14]",
            b"2 2 10 10 re f",
        ),
    ));
    o.push((
        46,
        stream(
            "/Type/XObject/Subtype/Form/BBox[0 0 14 14]",
            b"2 2 10 10 re S",
        ),
    ));
    let mut put = |n: u32, s: &str| o.push((n, s.as_bytes().to_vec()));
    // Layers.
    put(
        50,
        "<</Type/OCG/Name(Base)/Intent/View/Usage<</Print<</PrintState/ON/Subtype/Print>>>>>>",
    );
    put(51, "<</Type/OCG/Name(Child)>>");
    put(52, "<</Type/OCG/Name(Hidden)>>");
    // Attachments.
    put(60, "<</Names[(a.txt)61 0 R(b.bin)63 0 R]>>");
    put(
        61,
        "<</Type/Filespec/F(a.txt)/UF(a.txt)/Desc(A text)/AFRelationship/Data/EF<</F 62 0 R>>>>",
    );
    put(
        63,
        "<</Type/Filespec/F(b.bin)/UF<FEFF0062002E00620069006E>/EF<</F 64 0 R>>>>",
    );
    o.push((
        62,
        stream(
            "/Type/EmbeddedFile/Subtype/text#2Fplain/Params<</Size 5/ModDate(D:20260101)>>",
            b"hello",
        ),
    ));
    o.push((
        64,
        flate(
            "/Type/EmbeddedFile/Params<</Size 256>>",
            &(0..=255).collect::<Vec<u8>>(),
        ),
    ));
    let mut put = |n: u32, s: &str| o.push((n, s.as_bytes().to_vec()));
    // An article, structure, metadata, a thumbnail.
    put(70, "<</Type/Thread/F 71 0 R/I<</Title(Story)>>>>");
    put(
        71,
        "<</Type/Bead/T 70 0 R/N 71 0 R/V 71 0 R/P 3 0 R/R[30 440 200 480]>>",
    );
    o.push((80, stream("/Type/Metadata/Subtype/XML", b"<?xpacket begin='' id='W5M0MpCehiHzreSzNTczkc9d'?><x:xmpmeta xmlns:x='adobe:ns:meta/'><rdf:RDF xmlns:rdf='http://www.w3.org/1999/02/22-rdf-syntax-ns#'><rdf:Description rdf:about='' xmlns:dc='http://purl.org/dc/elements/1.1/'><dc:title><rdf:Alt><rdf:li xml:lang='x-default'>Panels</rdf:li></rdf:Alt></dc:title></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end='w'?>")));
    o.push((81, stream("", b"private data")));
    o.push((
        82,
        stream(
            "/Width 2/Height 2/ColorSpace/DeviceGray/BitsPerComponent 8",
            &[0, 90, 180, 255],
        ),
    ));
    let mut put = |n: u32, s: &str| o.push((n, s.as_bytes().to_vec()));
    put(90, "<</Type/StructTreeRoot/K 91 0 R/ParentTree<</Nums[0[92 0 R]]>>/ParentTreeNextKey 1/RoleMap<</Para/P>>>>");
    put(
        91,
        "<</Type/StructElem/S/Document/P 90 0 R/K[92 0 R]/Lang(vi-VN)>>",
    );
    put(
        92,
        "<</Type/StructElem/S/Para/P 91 0 R/Pg 3 0 R/K 0/ActualText(First page text)>>",
    );
    put(
        95,
        "<</Title(Panels)/Author(An)/Custom_Key(kept)/CreationDate(D:20260101000000Z)>>",
    );
    pdf_with(
        &o,
        "/Info 95 0 R/ID[<00112233445566778899AABBCCDDEEFF><00112233445566778899AABBCCDDEEFF>]",
    )
}
