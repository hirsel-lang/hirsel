import {readFileSync, writeFileSync} from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import zlib from 'node:zlib';
import * as esbuild from 'esbuild';
import ts from 'typescript';

const root = path.dirname(fileURLToPath(import.meta.url));
const outDir = process.argv[2] ?? 'dist';
const parsed = ts.parseJsonConfigFileContent({
  extends: './tsconfig.json',
  compilerOptions: {outDir, types: []},
  include: [],
  files: ['app.ts', 'durable-browser.ts', 'live.ts', 'local.ts', 'local-feed.ts', 'memory.ts', 'signals.ts', 'testing.ts'],
}, ts.sys, root);
const program = ts.createProgram(parsed.fileNames, parsed.options);
const checker = program.getTypeChecker();
const f = ts.factory;

function check(diagnostics) {
  if (diagnostics.length === 0) return;
  process.stderr.write(ts.formatDiagnosticsWithColorAndContext(diagnostics, {
    getCurrentDirectory: ts.sys.getCurrentDirectory,
    getCanonicalFileName: file => file,
    getNewLine: () => ts.sys.newLine,
  }));
  process.exit(1);
}

function templates(node) {
  return (node.typeParameters ?? []).map(p => {
    const constraint = p.constraint ? `{${p.constraint.getText()}} ` : '';
    const name = p.name.getText();
    return `@template ${constraint}${p.default ? `[${name}=${p.default.getText()}]` : name}`;
  });
}
function annotations(node) {
  const tags = templates(node);
  for (const [i, p] of (node.parameters ?? []).entries()) {
    if (p.name.getText() === 'this') {
      tags.push(`@this {${p.type.getText()}}`);
      continue;
    }
    // Preserve the contextual type attached to a surrounding node.
    if (!p.type) continue;
    const rest = p.dotDotDotToken && ts.isArrayTypeNode(p.type);
    const type = rest ? p.type.elementType.getText() : p.type.getText();
    const name = ts.isIdentifier(p.name) ? p.name.text : `arg${i}`;
    const optional = p.questionToken || p.initializer;
    tags.push(`@param {${rest ? '...' : ''}${type}} ${optional ? `[${name}]` : name}`);
  }
  if (node.type) tags.push(`@returns {${node.type.getText()}}`);
  return tags;
}
function comment(node, tags) {
  if (tags.length) {
    ts.addSyntheticLeadingComment(node, ts.SyntaxKind.MultiLineCommentTrivia,
      '*\n * ' + tags.join('\n * ') + '\n ', true);
  }
  return node;
}
// TypeScript strips annotations before writing JS. Preserve them as JSDoc so
// projects that include the emitted JS can type-check it directly.
const preserveTypes = context => {
  // Keep the JSDoc line breaks inside parentheses even after return or yield.
  const cast = (expr, type) => f.createParenthesizedExpression(
    comment(f.createParenthesizedExpression(expr), [`@type {${type}}`]));
  const typeOf = node => checker.typeToString(checker.getTypeAtLocation(node), node,
      ts.TypeFormatFlags.NoTruncation | ts.TypeFormatFlags.UseFullyQualifiedType)
    .replace(/import\("([^"]+)"\)/g, (full, imported) => {
      const relative = path.relative(root, imported);
      return relative.startsWith('..') ? full : `import("./${relative.split(path.sep).join('/')}.js")`;
    });
  function visit(node) {
    if (ts.isImportDeclaration(node) && node.importClause) {
      const names = node.importClause.namedBindings;
      if (names && ts.isNamedImports(names)) {
        const entries = names.elements.filter(name => node.importClause.isTypeOnly || name.isTypeOnly);
        if (entries.length) {
          const names = entries.map(e => e.getText().replace(/^type\s+/, '')).join(', ');
          const typeImport = comment(f.createNotEmittedStatement(node), [
            `@import {${names}} from ${node.moduleSpecifier.getText()}`,
          ]);
          return [typeImport, node];
        }
      }
    } else if (ts.isTypeAliasDeclaration(node) || ts.isInterfaceDeclaration(node)) {
      const parts = ts.isTypeAliasDeclaration(node) ? node.type.getText() :
        [...(node.heritageClauses ?? []).flatMap(c => c.types.map(t => t.getText())),
          '{ ' + node.members.map(m => m.getText().replace(/;$/, '')).join('; ') + ' }'].join(' & ');
      return [comment(f.createNotEmittedStatement(node), [
        ...templates(node), `@typedef {${parts}} ${node.name.text}`]), node];
    } else if (ts.isAsExpression(node) || ts.isTypeAssertionExpression(node)) {
      return cast(ts.visitNode(node.expression, visit), node.type.getText());
    } else if (ts.isNonNullExpression(node)) {
      return cast(ts.visitNode(node.expression, visit), typeOf(node));
    } else if (ts.isNewExpression(node) && node.typeArguments?.length) {
      return cast(ts.visitEachChild(node, visit, context), typeOf(node));
    } else if (ts.isCallExpression(node) && node.typeArguments?.length &&
      (ts.isIdentifier(node.expression) || ts.isPropertyAccessExpression(node.expression))) {
      const args = node.typeArguments.map(type => type.getText()).join(', ');
      const callable = cast(ts.visitNode(node.expression, visit),
        `typeof ${node.expression.getText()}<${args}>`);
      return f.updateCallExpression(node, callable, undefined, node.arguments.map(arg => ts.visitNode(arg, visit)));
    } else if (ts.isFunctionLike(node) && node.body) {
      const tags = annotations(node);
      const emitted = ts.visitEachChild(node, visit, context);
      if (!tags.length) return emitted;
      const annotated = comment(emitted, tags);
      return ts.isArrowFunction(node) || ts.isFunctionExpression(node)
        ? f.createParenthesizedExpression(annotated) : annotated;
    } else if (ts.isClassLike(node)) {
      comment(node, [...templates(node), ...(node.heritageClauses ?? []).flatMap(c =>
        c.types.map(t => `@${c.token === ts.SyntaxKind.ImplementsKeyword ? 'implements' : 'extends'} {${t.getText()}}`))]);
    } else if (ts.isVariableStatement(node)) {
      const declarations = node.declarationList.declarations;
      if (declarations.some(d => d.type)) {
        return declarations.map(d => {
          let declaration = ts.visitEachChild(d, visit, context);
          if (d.exclamationToken && d.type && !d.initializer) {
            declaration = f.updateVariableDeclaration(declaration, declaration.name,
              declaration.exclamationToken, declaration.type,
              cast(cast(f.createIdentifier('undefined'), 'unknown'), d.type.getText()));
          }
          const list = f.updateVariableDeclarationList(node.declarationList, [declaration]);
          const statement = f.updateVariableStatement(node, node.modifiers, list);
          return d.type ? comment(statement, [`@type {${d.type.getText()}}`]) : statement;
        });
      }
    } else if (ts.isPropertyDeclaration(node) && node.type) {
      const type = node.type.getText();
      if (node.exclamationToken && !node.initializer) {
        const value = cast(cast(f.createIdentifier('undefined'), 'unknown'), type);
        node = f.updatePropertyDeclaration(node, node.modifiers, node.name, node.exclamationToken,
          node.type, value);
      }
      comment(node, [`@type {${node.questionToken ? `(${type}) | undefined` : type}}`]);
    }
    return ts.visitEachChild(node, visit, context);
  }
  return sf => ts.visitNode(sf, visit);
};
check([...parsed.errors, ...ts.getPreEmitDiagnostics(program)]);
check(program.emit(undefined, undefined, undefined, false, {before: [preserveTypes]}).diagnostics);

// The Node storage driver and the opt-in Tap entry use their declarations for
// type checking. Browser runtime JS also preserves annotations for checkJs.
const extras = ts.parseJsonConfigFileContent({
  extends: './tsconfig.json',
  compilerOptions: {outDir, types: ['node'], typeRoots: ['./node_modules/@types']},
  include: [],
  files: ['node.ts', 'tap.ts'],
}, ts.sys, root);
const extrasProgram = ts.createProgram(extras.fileNames, extras.options);
check([...extras.errors, ...ts.getPreEmitDiagnostics(extrasProgram)]);
const extraFiles = new Set(['node.js', 'node.d.ts', 'node-kept.js', 'node-kept.d.ts', 'tap.js', 'tap.d.ts']);
check(extrasProgram.emit(undefined, (file, contents, bom) => {
  if (!extraFiles.has(path.basename(file))) return;
  const source = file.endsWith('.js') ? '// @ts-nocheck\n' + contents : contents;
  ts.sys.writeFile(file, source, bom);
}).diagnostics);

// Public browser entrypoints bundled into the single minified browser client.
// `tap.ts` stays separate per CAP-9 so the plain client carries no Tap recorder.
const browserModules = [
  {source: './app.ts', publicPath: 'app.js', dts: './app.d.ts'},
  {source: './durable-browser.ts', publicPath: 'durable-browser.js', dts: './durable-browser.d.ts'},
  {source: './live.ts', publicPath: 'live.js', dts: './live.d.ts'},
  {source: './local.ts', publicPath: 'local.js', dts: './local.d.ts'},
  {source: './local-feed.ts', publicPath: 'local-feed.js', dts: './local-feed.d.ts'},
  {source: './memory.ts', publicPath: 'memory.js', dts: './memory.d.ts'},
  {source: './signals.ts', publicPath: 'signals.js', dts: './signals.d.ts'},
  {source: './testing.ts', publicPath: 'testing.js', dts: './testing.d.ts'},
  {source: './delivery.ts', publicPath: 'delivery.js', dts: './delivery.d.ts'},
  {source: './persistence.ts', publicPath: 'persistence.js', dts: './persistence.d.ts'},
  {source: './credit.ts', publicPath: 'credit.js', dts: './credit.d.ts'},
  {source: './kept.ts', publicPath: 'kept.js', dts: './kept.d.ts'},
  {source: './kernel.ts', publicPath: 'kernel.js', dts: './kernel.d.ts'},
  {source: './http-subscribe.js', publicPath: 'http-subscribe.js', dts: './http-subscribe.d.ts'},
  {source: './protocol/codec.js', publicPath: 'protocol/codec.js', dts: './protocol/codec.d.ts'},
  {source: './protocol/frame.js', publicPath: 'protocol/frame.js', dts: './protocol/frame.d.ts'},
  {source: './protocol/step.js', publicPath: 'protocol/step.js', dts: './protocol/step.d.ts'},
];

function compressCopies(filePath, contents) {
  const gz = zlib.gzipSync(contents, {level: 9});
  const br = zlib.brotliCompressSync(contents, {
    params: {
      [zlib.constants.BROTLI_PARAM_MODE]: zlib.constants.BROTLI_MODE_TEXT,
      [zlib.constants.BROTLI_PARAM_QUALITY]: 11,
      [zlib.constants.BROTLI_PARAM_SIZE_HINT]: contents.length,
    },
  });
  writeFileSync(filePath + '.gz', gz);
  writeFileSync(filePath + '.br', br);
}

const resolvedOutDir = path.resolve(root, outDir);
const browserEntrySource = browserModules.map(m => `export * from '${m.source}';`).join('\n') + '\n';
const bundleResult = await esbuild.build({
  stdin: {
    contents: browserEntrySource,
    resolveDir: root,
    sourcefile: 'browser-entry.ts',
    loader: 'ts',
  },
  bundle: true,
  format: 'esm',
  platform: 'browser',
  target: ['es2022'],
  minify: true,
  sourcemap: true,
  sourcesContent: false,
  metafile: true,
  outfile: path.join(resolvedOutDir, 'client.js'),
  write: false,
});
for (const file of bundleResult.outputFiles) {
  writeFileSync(file.path, file.contents);
  if (file.path.endsWith('.js')) compressCopies(file.path, file.contents);
}
const bundleOutputMeta = Object.values(bundleResult.metafile.outputs).find(o => o.exports?.length);
const runtimeExports = new Set(bundleOutputMeta?.exports ?? []);

// Separate opt-in browser Tap bundle importing shared runtime symbols from `./client.js`.
const tapExternals = new Set(['./live.js', './protocol/frame.js', './protocol/step.js']);
const tapResult = await esbuild.build({
  entryPoints: [path.join(root, 'tap.ts')],
  bundle: true,
  format: 'esm',
  platform: 'browser',
  target: ['es2022'],
  minify: true,
  sourcemap: false,
  outfile: path.join(resolvedOutDir, 'tap.browser.js'),
  write: false,
  plugins: [{
    name: 'external-client-bundle',
    setup(build) {
      build.onResolve({filter: /^\.\//}, args => {
        if (tapExternals.has(args.path)) return {path: './client.js', external: true};
        return null;
      });
    },
  }],
});
for (const file of tapResult.outputFiles) {
  writeFileSync(file.path, file.contents);
  if (file.path.endsWith('.js')) compressCopies(file.path, file.contents);
}

// Generate `dist/client.d.ts` re-exporting every runtime value symbol from the
// individual `.d.ts` files (filtered by esbuild's actual JS exports so type-only
// symbols never collide or masquerade as values).
const dtsInputPaths = browserModules.map(m => {
  const inOut = path.join(resolvedOutDir, m.dts);
  return ts.sys.fileExists(inOut) ? inOut : path.join(root, m.dts);
});
const dtsProgram = ts.createProgram(dtsInputPaths, {
  ...parsed.options,
  noEmit: true,
  declaration: false,
  checkJs: false,
  allowJs: false,
});
const dtsChecker = dtsProgram.getTypeChecker();
const exportedValues = new Set();
const dtsLines = ['// Generated by emit-runtime.mjs. Runtime exports of the single browser client bundle.'];
function isValueExport(sym) {
  const decls = sym.getDeclarations() ?? [];
  if (decls.length > 0 && decls.every(d =>
    ts.isTypeAliasDeclaration(d) || ts.isInterfaceDeclaration(d) ||
    (ts.isExportSpecifier(d) && (d.isTypeOnly || d.parent?.parent?.isTypeOnly))
  )) return false;
  const resolved = (sym.flags & ts.SymbolFlags.Alias) ? dtsChecker.getAliasedSymbol(sym) : sym;
  return (resolved.flags & ts.SymbolFlags.Value) !== 0;
}
for (let i = 0; i < browserModules.length; i++) {
  const mod = browserModules[i];
  const sf = dtsProgram.getSourceFile(dtsInputPaths[i]);
  if (!sf) throw new Error(`missing declaration file for ${mod.publicPath}`);
  const sym = dtsChecker.getSymbolAtLocation(sf);
  if (!sym) continue;
  const names = [];
  for (const exp of dtsChecker.getExportsOfModule(sym)) {
    if (!runtimeExports.has(exp.name)) continue;
    if (!isValueExport(exp)) continue;
    if (exportedValues.has(exp.name)) continue;
    exportedValues.add(exp.name);
    names.push(exp.name);
  }
  names.sort();
  if (names.length > 0) {
    dtsLines.push(`export {${names.join(', ')}} from './${mod.publicPath}';`);
  }
}
for (const name of runtimeExports) {
  if (!exportedValues.has(name)) {
    throw new Error(`client.d.ts missed runtime export ${name}`);
  }
}
const clientDtsPath = path.join(resolvedOutDir, 'client.d.ts');
writeFileSync(clientDtsPath, dtsLines.join('\n') + '\n');

// Verify `client.d.ts` type-checks cleanly against the emitted declarations.
// Copy protocol/http-subscribe declarations only in memory via custom compiler host.
const verifyHost = ts.createCompilerHost(parsed.options);
const origFileExists = verifyHost.fileExists.bind(verifyHost);
const origReadFile = verifyHost.readFile.bind(verifyHost);
const fallbackPath = file => {
  const rel = path.relative(resolvedOutDir, file);
  if (file.endsWith('.d.ts') && !rel.startsWith('..') && !origFileExists(file)) {
    const src = path.join(root, rel);
    if (origFileExists(src)) return src;
  }
  return file;
};
verifyHost.fileExists = file => origFileExists(fallbackPath(file));
verifyHost.readFile = file => origReadFile(fallbackPath(file));
const verifyProgram = ts.createProgram([clientDtsPath], {
  ...parsed.options,
  noEmit: true,
  declaration: false,
  checkJs: false,
  allowJs: false,
}, verifyHost);
check(ts.getPreEmitDiagnostics(verifyProgram));
