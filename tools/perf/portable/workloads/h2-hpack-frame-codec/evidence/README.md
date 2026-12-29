# First use on 2026-12-29

The portable runner reported `passed=true` and eight `ok` results.
The runner source was from `ec9a995a4783920ef3f53fffe1655f7cfba3c92c`.
The shared kit revision was `6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1`.
The measurement covered the four [selected rows](../workload.json).
The executable SHA-256 values were

~~~text
bc6df76c2345329746cc75177bad978a0b80104297b84eb55053368148fbdfd6  hirsel
0a7cf724abd2d256a596831c3139fa9912653c3b9081f12ab4a63fde20753c7b  peer
~~~

The build host ran the portable prepare phase including both decoders and all
[frozen digests](../corpus.sha256). The measurement host checked the prepared
inputs again after transfer. Both were physical Core i9-13900 machines.
On the measurement host, Linux 7.0.0-22-generic, the governor was powersave,
turbo was on and load1 was 4.66 throughout. CPU 6 and sibling 7 were both
100% idle in the preceding one-second observation. The portable runner
restricted each engine to CPU 6 and requested the four user-mode events
directly from the P-core PMU. Each series excludes one warm-up. These are
the runner's per-sample values, with nanoseconds converted from per-block
values to totals. Sample numbers within each row correspond to paired runs.

## Oracle and admission

Both encoders supplied 19,667 blocks each. Both decoders matched the
ordered fields, flags and full tables on each of those streams and on
the 3,283 original examples. All 256 negative cases, frame transcripts,
scheduler checks and nine frozen digests passed. After moving the two
archives under `fixtures/`, setup reproduced both image digests above
and all nine transcript digests. The focused tests executed with no
cache hits, skips or failures.

~~~text
pass executed local/perf_h2_hpack_frame_codec@1/main/appendix_c_integers_and_invalid_blocks
pass executed local/perf_h2_hpack_frame_codec@1/main/continuation_and_priority_order
pass executed local/perf_mine@1/manifest_laws/every_admitted_candidate_names_a_live_workload
~~~

## Portable measurements

~~~tsv
row	engine	sample	instructions	cycles	branch_misses	cache_misses	kernel_ns
encode	hirsel	1	414318057	88207507	310368	142032	18094920
encode	hirsel	2	414318058	88517453	309955	146389	18156849
encode	hirsel	3	414318058	88373448	308778	145158	18307587
encode	hirsel	4	414318057	88185789	311457	145549	17767544
encode	hirsel	5	414318057	88162734	309928	146023	17739393
encode	nghttp2	1	351073747	111168611	1039987	217754	23230712
encode	nghttp2	2	351073748	111424578	1047912	223147	23828963
encode	nghttp2	3	351073748	113336219	1049502	156757	23239644
encode	nghttp2	4	351073748	112913420	1054624	155009	23546426
encode	nghttp2	5	351073748	113068756	1057409	155038	23662013
decode	hirsel	1	314302964	139698826	1464313	47927	28827049
decode	hirsel	2	314302962	139910112	1460463	33639	28256492
decode	hirsel	3	314302963	140252590	1462848	29544	28928584
decode	hirsel	4	314302963	140064208	1459462	30840	29315642
decode	hirsel	5	314302963	140455929	1459976	28168	28222416
decode	nghttp2	1	318941256	220739728	2513774	42795	47178472
decode	nghttp2	2	318941255	221032081	2513857	37564	46080393
decode	nghttp2	3	318941255	221056684	2511402	38012	45294430
decode	nghttp2	4	318941255	221404060	2514262	38114	45722190
decode	nghttp2	5	318941255	220999769	2509257	43112	46083630
frame	hirsel	1	17844540	4591604	14603	19830	991897
frame	hirsel	2	17844540	4672060	14680	20078	968768
frame	hirsel	3	17844540	4830494	14730	27506	1001407
frame	hirsel	4	17844540	4601713	14648	17016	956384
frame	hirsel	5	17844539	4721035	14564	23054	978619
frame	nghttp2	1	8818627	4073139	3531	88392	865504
frame	nghttp2	2	8818626	4064581	3548	88970	842358
frame	nghttp2	3	8818627	4085377	3552	88072	849107
frame	nghttp2	4	8818627	4053495	3505	90132	871010
frame	nghttp2	5	8818627	4032593	3525	85007	837930
refuse	hirsel	1	1350633	245923	225	314	48241
refuse	hirsel	2	1350633	243702	217	311	50274
refuse	hirsel	3	1350633	242211	228	293	50027
refuse	hirsel	4	1350633	242201	223	352	47825
refuse	hirsel	5	1350633	246685	240	333	48782
refuse	nghttp2	1	1728435	482863	266	11144	127949
refuse	nghttp2	2	1728435	498949	303	11225	128947
refuse	nghttp2	3	1728435	910016	273	11085	212668
refuse	nghttp2	4	1728435	869343	249	10661	204054
refuse	nghttp2	5	1728435	917754	312	12227	210106
~~~

The following supplemental FIFO run on CPU 8 of the build host used
`taskset` first with the P-core mask and then with CPU 8. The generic
`instructions:u,cycles:u,branch-misses:u,cache-misses:u` selector exposed
both PMUs. All 32 P-core events ran for 100.00% of the window and all 32
corresponding E-core events printed `<not counted>`. The timings from this
shared host are excluded from the portable medians.

## Counter verification

~~~tsv
row	engine	blocks	checksum	instructions	cycles	branch_misses	cache_misses
decode	hirsel	16384	148224	314303122	181107365	1493755	68501
decode	peer	16384	148224	318940008	268281885	2567224	60407
encode	hirsel	16384	8796973	414318201	144786993	287425	240405
encode	peer	16384	8750728	351072481	170465712	1040570	175936
frame	hirsel	16384	22033484	17843956	7322338	14932	94503
frame	peer	16384	22033484	8818627	4736882	3670	113964
refuse	hirsel	4096	4096	1350753	460491	230	503
refuse	peer	4096	4096	1728436	817003	393	24952
~~~

The separate `hirsel prof exec` captures used CPU 8 at 199 Hz.
All rankings were shown. Repeated captures of a mode are combined by
summing periods and counts for the same executable.
The sampling fraction is the sampled share of the counted period.
Incomplete stacks affect caller attribution. Function samples include
callees and self periods exclude them. The refusal profile includes
decoder creation and teardown between repeated batches. Neither operation
is in the measured refusal window.

## Profile coverage

~~~tsv
row	captures	samples	incomplete_stacks	sampled_pct	retained_cycles
decode	1	5731	4	94.83	108284233747
encode	1	7905	3	94.39	137144743196
frame	6	6454	135	94.46	117975397457
refuse	44	8820	106	94.43	167079881478
~~~

## Top six functions by self cycles

~~~tsv
row	samples	self_cycles	self_pct	function
decode	4761	90211370063	83.31	hirsel.ai/http_wire@1/field_coding/decode_symbols
decode	5706	3062815024	2.83	hirsel.ai/h2@6/hpack/decode_with
decode	134	2492512563	2.3	hirsel.ai/http_wire@1/field_coding/read_prefixed
decode	94	1762162452	1.63	move_bytes
decode	147	1655943353	1.53	hirsel.ai/h2@6/hpack/push
decode	4872	1527159166	1.41	hirsel.ai/http_wire@1/field_coding/huffman_decode
encode	3261	56226508941	41.0	hirsel.ai/http_wire@1/field_coding/huffman_encode
encode	1154	19923039477	14.53	hirsel.ai/http_wire@1/field_coding/huffman_len
encode	658	11512568597	8.39	hirsel.ai/http_wire@1/field_index/mix
encode	408	7090979607	5.17	same_bytes
encode	396	6902428383	5.03	hirsel.ai/h2@6/hpack/static_field
encode	7878	6516290959	4.75	hirsel.ai/h2@6/hpack/encode
frame	2377	43459103130	36.84	move_bytes
frame	6337	16316279796	13.83	local/perf_h2_hpack_frame_codec@1/main/framing
frame	2958	10456380475	8.86	hirsel.ai/h2@6/frame/write_within
frame	440	8124769573	6.89	hirsel.ai/h2@6/frame/read_header
frame	407	7475626997	6.34	hirsel.ai/h2@6/frame/framed
frame	1462	6840113289	5.8	core/bytebuf/append_within
refuse	2313	41910075262	25.08	hirsel.ai/h2@6/hpack/decoder
refuse	8785	29649224700	17.75	local/perf_h2_hpack_frame_codec@1/main/main
refuse	3563	21808862392	13.05	hirsel.ai/h2@6/hpack/decode_with
refuse	978	18781041138	11.24	hirsel.ai/http_wire@1/field_coding/read_prefixed
refuse	1077	12478889846	7.47	{release:Decoder}
refuse	532	9331341344	5.58	hirsel.ai/http_wire@1/field_coding/decode_symbols
~~~

## Capture quality

~~~tsv
capture	samples	incomplete_stacks	lost	unresolved	sampled_pct
decode	5731	4	0	0	94.83
encode	7905	3	0	0	94.39
frame-0	1128	22	0	0	94.23
frame-1	910	18	0	0	94.78
frame-2	793	24	0	0	94.71
frame-3	1045	19	0	0	94.54
frame-4	1426	26	0	0	94.26
frame-5	1152	26	0	0	94.38
refuse-0	245	4	0	0	94.55
refuse-1	168	1	0	0	94.94
refuse-10	181	2	0	0	94.85
refuse-11	171	3	0	0	94.74
refuse-12	178	4	0	0	94.19
refuse-13	179	3	0	0	94.76
refuse-14	173	2	0	0	95.1
refuse-15	172	1	0	0	95.3
refuse-16	194	2	0	0	95.01
refuse-17	169	3	0	0	94.5
refuse-18	171	2	0	0	94.84
refuse-19	173	1	0	0	95.13
refuse-2	172	3	0	0	94.55
refuse-20	175	2	0	0	95.52
refuse-21	172	3	0	0	94.11
refuse-22	194	2	0	0	95.0
refuse-23	196	3	0	0	94.46
refuse-24	216	1	0	0	93.93
refuse-25	206	4	0	0	94.36
refuse-26	203	2	0	0	94.25
refuse-27	235	3	0	0	92.63
refuse-28	245	4	0	0	92.98
refuse-29	190	1	0	0	94.08
refuse-3	187	1	0	0	94.94
refuse-30	205	2	0	0	94.74
refuse-31	216	4	0	0	93.24
refuse-32	194	2	0	0	94.39
refuse-33	203	3	0	0	93.61
refuse-34	206	1	0	0	94.57
refuse-35	279	3	0	0	93.96
refuse-36	271	2	0	0	93.63
refuse-37	210	2	0	0	94.27
refuse-38	205	2	0	0	94.9
refuse-39	206	1	0	0	95.35
refuse-4	166	3	0	0	94.58
refuse-40	245	4	0	0	94.43
refuse-41	258	4	0	0	93.66
refuse-42	292	3	0	0	93.83
refuse-43	248	2	0	0	94.17
refuse-5	173	1	0	0	94.98
refuse-6	166	2	0	0	94.56
refuse-7	168	2	0	0	94.41
refuse-8	172	2	0	0	95.65
refuse-9	172	4	0	0	94.61
~~~

The matched reductions used the [vein manifest](../../../../mine/veins/vein.hdata),
the same release kit, GCC 15.2 with `-O3 -march=x86-64-v3 -ffp-contract=off`,
and each existing baseline's three iteration counts. Each of five rounds
alternated which engine ran first. All 60 results matched the frozen stdout
for their input. The counts include startup. The difference between the
outer medians divided by the iteration difference removes constant work.
All 120 P-core events had 100.00% coverage and the 120 matching E-core
events were uncounted. CPU 8 shared the physical core with other work,
so use the instruction slopes for diagnosis.

## Reduction controls

~~~tsv
reduction	engine	iterations	round	instructions	cycles	stdout
x64-qpack-low-word-store	vein	100003	1	1609037	896072	11894413693695749411
x64-qpack-low-word-store	vein	100003	2	1609036	924987	11894413693695749411
x64-qpack-low-word-store	vein	100003	3	1609037	889925	11894413693695749411
x64-qpack-low-word-store	vein	100003	4	1609037	941609	11894413693695749411
x64-qpack-low-word-store	vein	100003	5	1609037	878388	11894413693695749411
x64-qpack-low-word-store	vein	4100003	1	61609084	21404014	4594896052698244380
x64-qpack-low-word-store	vein	4100003	2	61609086	21268544	4594896052698244380
x64-qpack-low-word-store	vein	4100003	3	61609086	21750524	4594896052698244380
x64-qpack-low-word-store	vein	4100003	4	61609086	21003755	4594896052698244380
x64-qpack-low-word-store	vein	4100003	5	61609087	20911465	4594896052698244380
x64-qpack-low-word-store	vein	8100003	1	121609089	41087730	9977861310644614763
x64-qpack-low-word-store	vein	8100003	2	121609103	40661132	9977861310644614763
x64-qpack-low-word-store	vein	8100003	3	121609093	41586037	9977861310644614763
x64-qpack-low-word-store	vein	8100003	4	121609097	40999182	9977861310644614763
x64-qpack-low-word-store	vein	8100003	5	121609092	41706534	9977861310644614763
x64-qpack-low-word-store	twin	100003	1	1215481	779069	11894413693695749411
x64-qpack-low-word-store	twin	100003	2	1215481	783738	11894413693695749411
x64-qpack-low-word-store	twin	100003	3	1215481	846489	11894413693695749411
x64-qpack-low-word-store	twin	100003	4	1215482	849991	11894413693695749411
x64-qpack-low-word-store	twin	100003	5	1215482	862036	11894413693695749411
x64-qpack-low-word-store	twin	4100003	1	45215509	18305631	4594896052698244380
x64-qpack-low-word-store	twin	4100003	2	45215510	18379289	4594896052698244380
x64-qpack-low-word-store	twin	4100003	3	45215509	18356602	4594896052698244380
x64-qpack-low-word-store	twin	4100003	4	45215509	18379611	4594896052698244380
x64-qpack-low-word-store	twin	4100003	5	45215510	18313304	4594896052698244380
x64-qpack-low-word-store	twin	8100003	1	89215513	35969003	9977861310644614763
x64-qpack-low-word-store	twin	8100003	2	89215515	35793890	9977861310644614763
x64-qpack-low-word-store	twin	8100003	3	89215515	35878506	9977861310644614763
x64-qpack-low-word-store	twin	8100003	4	89215517	35815093	9977861310644614763
x64-qpack-low-word-store	twin	8100003	5	89215525	35674337	9977861310644614763
x64-long-byte-copy	vein	1003	1	2726829	1385575	13591520444142081770
x64-long-byte-copy	vein	1003	2	2726828	1347979	13591520444142081770
x64-long-byte-copy	vein	1003	3	2726827	1343601	13591520444142081770
x64-long-byte-copy	vein	1003	4	2726827	1405811	13591520444142081770
x64-long-byte-copy	vein	1003	5	2726827	1349380	13591520444142081770
x64-long-byte-copy	vein	101003	1	148626048	59461763	9774675638410953049
x64-long-byte-copy	vein	101003	2	148626049	59946576	9774675638410953049
x64-long-byte-copy	vein	101003	3	148626050	59109145	9774675638410953049
x64-long-byte-copy	vein	101003	4	148626051	61212293	9774675638410953049
x64-long-byte-copy	vein	101003	5	148626049	58388611	9774675638410953049
x64-long-byte-copy	vein	201003	1	294517690	121494080	7888380592005786485
x64-long-byte-copy	vein	201003	2	294517680	118622026	7888380592005786485
x64-long-byte-copy	vein	201003	3	294517680	117328296	7888380592005786485
x64-long-byte-copy	vein	201003	4	294517679	116891463	7888380592005786485
x64-long-byte-copy	vein	201003	5	294517678	118732812	7888380592005786485
x64-long-byte-copy	twin	1003	1	763398	1099026	13591520444142081770
x64-long-byte-copy	twin	1003	2	763398	1101334	13591520444142081770
x64-long-byte-copy	twin	1003	3	763399	1123228	13591520444142081770
x64-long-byte-copy	twin	1003	4	763398	1084960	13591520444142081770
x64-long-byte-copy	twin	1003	5	763398	1082732	13591520444142081770
x64-long-byte-copy	twin	101003	1	6263453	48499121	9774675638410953049
x64-long-byte-copy	twin	101003	2	6263454	49273057	9774675638410953049
x64-long-byte-copy	twin	101003	3	6263455	47015906	9774675638410953049
x64-long-byte-copy	twin	101003	4	6263454	47388025	9774675638410953049
x64-long-byte-copy	twin	101003	5	6263465	47875233	9774675638410953049
x64-long-byte-copy	twin	201003	1	11763466	97920317	7888380592005786485
x64-long-byte-copy	twin	201003	2	11763471	95649105	7888380592005786485
x64-long-byte-copy	twin	201003	3	11763482	95475959	7888380592005786485
x64-long-byte-copy	twin	201003	4	11763479	95968698	7888380592005786485
x64-long-byte-copy	twin	201003	5	11763464	95664342	7888380592005786485
~~~
