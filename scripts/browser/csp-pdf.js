// A one-page PDF ("CSP probe" in Helvetica) for the CSP page of test:browser (board #238), assembled here from its
// readable objects so the fixture holds no binary file and no encoded blob (board #251): the cross-reference table's
// offsets and the stream's length are computed, as a PDF writer does. Exported as base64, which renderPdf takes.
const OBJECTS = [
  '<< /Type /Catalog /Pages 2 0 R >>',
  '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
  '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>',
  'STREAM',
  '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
];
const CONTENT = 'BT /F1 18 Tf 20 50 Td (CSP probe) Tj ET';

function assemble() {
  let out = '%PDF-1.4\n';
  const offsets = [];
  OBJECTS.forEach((body, i) => {
    offsets.push(out.length);
    const text = body === 'STREAM' ? `<< /Length ${CONTENT.length} >>\nstream\n${CONTENT}\nendstream` : body;
    out += `${i + 1} 0 obj\n${text}\nendobj\n`;
  });
  const xref = out.length;
  out += `xref\n0 ${OBJECTS.length + 1}\n0000000000 65535 f \n`;
  for (const o of offsets) out += `${String(o).padStart(10, '0')} 00000 n \n`;
  out += `trailer\n<< /Size ${OBJECTS.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  return out;
}

export const PDF = btoa(assemble());
