function smallRecord(root, definitions) {
  const write = compileWriter(root, definitions, false);
  return [makeCodec(root, definitions), bytes => {
    const w = new Writer();
    w.bytes = bytes;
    w.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    return value => {
      w.size = 0;
      write(value, w);
    };
  }];
}
