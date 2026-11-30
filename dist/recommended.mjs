// wasm-runtime.js
var littleEndian = new Uint8Array(new Uint16Array([1]).buffer)[0] === 1;
function failure(status) {
  return status === 8 ? RangeError("Wasm decoder memory allocation failed") : Error(
    status === 2 ? "Invalid payload length" : status === 9 ? "Unsupported payload codec" : status === 10 ? "Unsupported memory optimization option" : status === 1 ? "Invalid payload character" : status === 3 ? "Invalid payload header" : status === 4 ? "Invalid payload padding" : status === 5 ? "Required payload integrity mode missing" : status === 7 ? "Payload digest mismatch" : "Wasm decoder failure"
  );
}
function warmWasm(api2, codecs, heavy) {
  let status = api2.warmup(codecs, heavy);
  if (status) throw failure(status);
}
function runWasm(api2, text, verifyFormat, dataKind, memoryHeavy) {
  let length = text.length;
  if (length < 2) throw failure(2);
  if (text.charCodeAt(0) !== 9) throw failure(9);
  let pointer = api2.input_ptr(length);
  if (pointer === 0 && length) throw failure(8);
  if (littleEndian) {
    let input = new Uint16Array(api2.memory.buffer, pointer, length);
    for (let i = 0; i < length; i++) input[i] = text.charCodeAt(i);
  } else {
    let input = new DataView(api2.memory.buffer, pointer, length * 2);
    for (let i = 0; i < length; i++)
      input.setUint16(i * 2, text.charCodeAt(i), !0);
  }
  let status = api2.decode(+verifyFormat, dataKind, +memoryHeavy);
  if (status) throw failure(status);
  return copyOutput(api2);
}
function copyOutput(api2) {
  let stored = api2.stored_len(), end = api2.payload_len(), bytes = new Uint8Array(stored);
  return bytes.set(new Uint8Array(api2.memory.buffer, api2.output_ptr(), stored)), end === stored ? bytes : bytes.subarray(0, end);
}

// loader.js
async function loadWasm(payload) {
  if (typeof WebAssembly > "u") throw Error("WebAssembly is required");
  if (typeof DecompressionStream > "u") throw Error("DecompressionStream is required");
  let compressed;
  if (Uint8Array.fromBase64) compressed = Uint8Array.fromBase64(payload);
  else {
    let text = atob(payload);
    compressed = new Uint8Array(text.length);
    for (let i = 0; i < text.length; i++) compressed[i] = text.charCodeAt(i);
  }
  let bytes = await new Response(new Blob([compressed]).stream().pipeThrough(new DecompressionStream("gzip"))).arrayBuffer();
  return (await WebAssembly.instantiate(bytes)).instance.exports;
}

// decoder.js
var api = await loadWasm("H4sIAAAAAAACAzRKVYEDMRCdcC4r45TUQRUsMzOT7X6VO/gIrCZDAID+uQnoMMlxHM+H3xfA5E++HweY6CkQTSFCEXvmMWYEAeXyqV/Ok2riKnjmZUU9YeCu5xSuB+QvysuuNcq2BqqKrv0RppXWlBaWa6ReDlw1bVF7HyL4YNVZV4JUN0s9OLMK4EaWJFtVzepuqSVbtmR57FdlLzPzrssR8ycmPD7mC4aD0pHnO/yX7Y/HzMzMzMzMzBx4zHfaucy8Ftif4jyOnurMysp89V52tS19rzb6bck5zKyZVYRSGRWpWCUqVZmafYq2EQy016cu9Wbq9ZnXwWX+P+7du5eduDhYDYWY5/NgE8TWRAfkiWalVlC+CZaNKleXf9rMPp86U6sSMbJb8QFS5FOrKEMC/TqtuDBXSLzh5IoQOEXhJXT5Ucr/3EPxs426GR/wnf+Hh6pXGlX6P3sofoES71+8q/Tv0v4n/qv0n2r8XzxU+l97nf+ehxP/O39v/Fc8GvuPe5P/o4dj/xPKfwUN2143avVni3N5/VpFFf9rS++eQ8E822w7x8PI7UCzNeGhCsENAiZIMLjfNw+4xP/MZ//YbydTR+b6A24SHJDc70cPuByD4HYxud+PH3CWU73YJTysuwkPjRtAc/4RDzkl3g+IsS9pt/0//c0P/mUUXIGRJO4EV1LImFe+nASBhdxXbsRD7vahOfUeDzFFpgF7SDlX6v/7K/78q+KpqyRTFtwaUoGYSq2aE8RO0ilOwNj6PCjKowPoHtHXSqz2f/tLX/traXA9ydUPrgstuRr0yBvcukwMg9uAC+igQIltidim3QgZHa70bKexRvlLNp7vLMfuokQjdUqibr7vNZSyvsRuoDIdzsH+Tezxok1O8GpiGuihL5P9QFDY/XqHgB7XZ06RomJiXIX+HH6vBbclIZtIkUmKlJeD1nQpV8bGvjMBGXIJzFGwNimn4YziH839xMoc/A3QqhobMltjnQjCUCoMCdhAgJKaOXpt3oY9Q1lOt8NFXmaXyRmLf4O4QIMNpBBOCcsaRiw7dAABQy35UlTYog0Ti5ySodWXxN9A1ZJWIcO+bHYngI1SAkrGnPFiztJfaJGRl9VugW4hZjG6JMcNieiSQK3aCerAdScc0UPZYuOWluU1b60jqzog5SVgLP4b2Gf6biBD1aJEwJBRbgtKdCVXhhRrou3aHGoXmaTMJGC4wlQfY2HKClMLRTfJNyepv+A9laybMiGALBO/TtRvScQ6iSF5G3ThAtfdZT27bVbZT8PLmZJG8i78XVnZZfoQaP3WCkqNnqBMBCXWWz0z3me2omfvkp7rK0z1MRI9B8IUM8ysY+OSni3vrZ4bMiGAdpn4YavmEJtzPWsYQdaTx0/6dqnb0+s5uqIn69gwyrGgxPDJ9GyeQs8dYWpyLT0nTPz6XE1szPXsIiZgXBesZ7OqZ/fp9dy+qmfS6mmuradGX/R019ITTPzmUtGlnj1Y0XP/Onrqq3qOWz13rq8nBsLU3rX03HtSPRvsip7b19FzfFVP0+ppr61n0uoZX0vP7Sd9PnuYiJ6j6+iZXNVzp9VzcH094YSp/Wvpuf8UekL0HF9Hz52respTwKfItfU0rZ6719JzvKrnmNkZLvTcEz31/1/PTRh57BcoDQaiZwUXYFBhLPnGCz0rSWnkRJaUEuDWVpiK0RemRpf1HD6Fns0c6JBX7awoOmJ+1ltF+a0enDyf25J1ByXZrZ45b22HV5F/m/25rMvb9syRLVAO2qdgQtxhgBEmkm/COw5uFNxYUg6C28NEUkqAPNejlqm+dMQIYKY67G4Y73pwdk4S2Cu7sOQNrjMHmkJjjAkDGLSAdqVdxwxnjB1JprGGYbuhhufc7hwWoGVCY5e9rzQ5FCD7Y3eBDlUjtyJ3jg7XgCZ7m+wCVI09ZK+TnaDGWFBo7MkvecSWZloERcJkDqSw5v0mUiHBgLyI4WBgZbUJLIc0zoREdLI6Js+cjh0qWEEhbmWKuUoLZCR+FwjDiMxYcGmYdropf+xN0d75M94Wv3NP+RdPndlX3lhlDvjH/5r8EegSb27XyhdW+R8Tj9Mv0mTfqlWjQbP3xQe8qtKl11aBZo3Xpy/Sf/FQ7IqbtXjihSdlT/rNh/fuRQ/bIxReT21s3mkO6PbBC/PuMd9cfJw5rrWPKGtUUvISR4h95+ybDz//76N3vv1Qv4OqUe34dlvblFwlpSovkyp33kOWl7gjK3D0dnd0+AO/fU+9Dy2IZAGODr/g76N3lJZT52c+OnGpLZb7R0rQupHSkSl9bAveH2xBZcnveiinTnl9stg8FFX/Zhy9z9JTkPl+SzP15hZZiVhU4OhrXdf/lnB6TP6fkjuZhPF5sKk/R5eKfeiZV4TWfNDE6+AUulATV9nEyJ/nrIjybz6qFZTPgn/ziVNIgkugSDdCe3Hxdpqkeokn0oNvzlz9JuWiY5qtEU0PlD8nMaksp0NCDU5CZoQXipsmRUYu+ZOX9st//udCIHsqq3gHqCiCN8ArVOl/j+667PojvkExpXtzDu1NsNpr0HbeY2ITIfpcyC7RIw6gURKLwdU2BfGE2N/TJ/7Bhx7JP8JWXllNoUJ95sG7S5+t5L/4FhvUly6+1HvsMy5a+HL2Fcg9dcVHBE8NMHW5vyefufh/+I6/+O+Ueez6+MwVyIh7H525AT/dtyeSEPE3UyfhMUTf7O4cvvixR9wxjh6hNmsec3cese+GOzh+hDzUVTmd/7O+fW1ErfQcTVt+lMcc7/boI4fqvWpm4bWzkvH7hsSG4oHRaZZZ045KFFaXyMgTnTqSM6G7+NRq1NJtwcY0qaau8MVtStgFAW7ojphK6VLRASnZICZiFhR0blKamJRYdWbs7CBb5aXT8mIzmklPoe7amtVCSj2ArKVrWczH3BTpYmZqFToeSKdnFBBzW9d+xPcZBUel7UAjCajo3flKxVrHVzEx0PSSs2anRidYQot6FW82x6uZlFOkd21KTacIrIKeg+JZDygCpQQUTf0jT/FRwrtQVosfKYNVBFYTWCRUEymqFmp+CVUqUH3n8VAFaHoZaLokNoWeEwvN/X+JvdQDesletgS6pPwqqwx0ldPqEiYtQH338UTry+LrJcaY+zKWlx/LpSHcupaLBcNL4Cn0ZYazqwynVxhOGThRpVH4vG3nCNLOPXogS2osVcpaRXXpOdRbJfU2h+v76njrCbvcsMesymG8QUFrzLtPpKnrJ2z35onavVm2e2w7AkURqkWDK3YjXcRN58KwKLQgK4mWjMBQ+gLZ1Baikc2oQBeUNNwW+bsyMM8Zfzoqczq46Ijckbh9fraYMZdnGpkhf0R+dN+91vOZEc9Is4v9Sg6LIbrqlviaXMqrWwSwLgm1ETS12ULDp/NtdL4Z3W+G/uZ38LtUvf+JK+7yu83HKCZVJC+0w+h9awVFbzY6sM5u1qx/xMI1DBedKe3TK3QmTh1zIIPpQk2bYqtEQ/hU6ZQcwH8kLzY38Ai3lm/QLgZ8zhnuyDES28jTqmyxp/yXDaZO7SsMfOfMjYg0rzEC3RxPyEfCTtwN/mVjHcpfNE3hIo+p3ULkv4yyrdH4Y/1gJ+Zg/hMt7ihPMfXRsfSvoshPu4hnyqhZGX1an8yLhXnRxwAFK5b6zqlLkGBwNBHf0nTx1A19euYSQQlyC8qhfxOB3GGQuxB1gALr9zkLffPEOhTfbI8IQRKR4rNKXf7H5f+heZKJP3uyiV97sokfazCE8gf8q04Pw6MJm1B859TU1f7HFf2upkrmrQluz+ZQQJDHexu1q3xD86RLM7V9ojBH7hXyKf+elQVXvjvrz+8vfpfYTsQR/PXCa+XU0tyZOQ85OkSI68iXE/JGzujFfymc42TNwjZsm6UdsR0t7ZjteGknbCdLO2U7XdoZ21lYwMsFHg0uR3lLoJWokE3dvn/7iXsGwTZyJgaX8YYrPkIo9LjWyCyjL6Gov+VvCQJiFUoaXIn8Nh93Wg479D1FVDRUAdVdS5BRERXyWyeIOsGjvLaKDyLDXkIXuDAf8K/T5M9oiaV19EDaDfT5V7YOcil3xP2MjakfndhNxuQUOtg4E26cPH8dbJ7eXaAk0LRnCMY5QkKQQwZ+2VZ0HhOKPjO06eWZ7c+pdhzqjd2m6ZSm55T7/LS0FQgqb+wcm7IA23O6+y9QqW9OmYGKjTyBKvn3QlRhjv9UgDPSEvvEOEVmIBlUaaT1ULUtV3n+ci0+kAZSbQXFjabm/RZzv8UianWp39Rqv6kr/aau9Ju60m/qSr+pK/2mrvSbWvabYjbVlX6L/J/1A5899P8ejlAjuekIhFdIsHufiyd3Xenzu9wRE5Rwk8YgQkQH1T/05eBqrT/ry7mFnlXgA8kl2OESsHUqh18h/YYtaJ/Ir5ypdLBmmrT/MfXudYIJp6Iss9Ko1vg0NhpE4LOxoRrfxhXnB+WX9SHY+ezkI7gfDhXl8jGhjD24ZRV1NNN8ZtVNxhMt0kb/IOClIh9u/Uo/5TS0wJQg2YRTPE1xAlEMChPwqS2qpKRycmIrf4FAZ3ZtmAb5LZ3PZZqd9eXYVJouQ1fEx+a3aHubn4tZdf5e3fdcvewLZtUnfVjyhauXfd6s+sbff3h39bLPmVXjX/6zD1697LNm1Wv/9d2/evWyL5xVd//5o16/etkXzapHv+VDf3D1si+eVR/6N0VYvexL/u8A8ikxkcyUerHz4PHbcvf6WZ0XnXI03ppUdbe3feN/+ayqLNeOGGgPMzNW98clMzNj5iveSlaQJWQJ+X6wxAHp6pjO6L4Bqy1VV1Xj6ZdX25DimW1J4862FVRRcvyd85wzdTRA+Vh8Y3Nre2f37Pzi8ur65tY00ENT8pzjGudtEy20lXxL4e6B0Ap3MzQJWwzj/3u2pJhtS/HMlqVxZwsKylNkySA8RbaNIkqK9SLKKCj5ksLtMYfCPQ5Nzs3+t6eaLUnxzE6kcWfzCspRZEkUjiJbirBexgR5JV9QuCfMoXDnQ5Mx64Tx3z0bKGYLUjyzXWnc2amCqiiyJIqKIluAg0CxHqCLqZLvKtwOCK1wB4iNwvs31jsdP/7zfm6q319Wpv9+1KW4+m86vV2zhb9MUjmrA+VMD5WzP1LuiDc652PTxcRMMUAOgZ3QFYUUfdgxku8zah5vbMbiO7tb2weHe/snp0fHNuByBQHGcOyYO1QIN7NO7+r9ZxxO7+j9d/z9b+swLnif8d6JE8s2sewTyzGx2BoXU8iiwAQJoewzWFFMkkKZcUMkGZlDgvQqoleZ64UkyQi9IZqYIoO8rTCRz9g8t0bIoxOhywCbhU9ivoj5c7GQoMMEb0ijxA2XU2lUI8gyXK4iQ/Aiw6twidcVXnfOKyQRg6hycQTpdy/9dlf6ZSKk+1wcoE/iPZYeREtndOk5hSJtXIxQQztcGmR5OnUOmc5aOJ1J4UjO7XNf60fYz3KxQ9Q+WqzRQZIpxH5ybUWyurTwv8lKirQ/t++jhiq6CJg6hyEjg3CD1QRZY+Rig9UiTOZkeXPE5tmaLDCTeGLTm9v0GJf78wJ73E/EvbnNBALk0UAKzreqsCItm3oGT/EnpxEOkdQZHLCK7i7NFIq7DheHqrsUCiZAyTgomwLapoyiyaNiSuiZIlrGQ9O0MTUt1EwTDdND3TTQNfXlaxouHx3jwkeHoo8+z59JIIUkxRQfNIppZDCimMEQWYpZvrko5sIXt431zibyGEwhsbywOfI//PWLOcy5yxxf5py39fkTOIesQpN5/6rdKnRkuYGg2x4v73HwyDNhWhCEmUGcHwgzozDMzPwpIbHCzPgFYVEeVvX4/PyYpbO6a2nGVas5u2p23qxZsGGg1VUn6RpZd+N9ryvianrTNTEdg3xVjKQpWxUDbHFV/BxBsg+mslUxuqkdWBXrh4Lo+lDlST3H1StPAVaJQZ8WvUU4UQ9ehJP0jMjMvFT+WPsWmTiCoHusfY3gKAK4+i8RHEPQOdYqYQOCyWPtUwRDgv6x9jGCEQGygoeUV4LWsRasSb29aoA87lBLwQI7XLBm3pb1BmOau+OG2hoCgU+7qO/2EnVC+9eTQU8Gfc3g4Zh/6VEx9ZIYsy57rCC2g4q5lpOomGbZR8UMyyYr+G7VFvKp8LOUahOp9swFi9BlCqf5yBwKOCT9YK+HAt5aKGCsQAFXURJbSZIEIJPE5pLYXBKbS2JzSWwuiY2SGEriVyTxkKShkjhKEqZVD3EQq/J7WQ8ThHoI9ZBMD9kdPcwGPXzUQ3ZdD1eZpAdA0oOglfQA6CU9ADpJD4DJpAdAP+kB0FQ9PPUQ1YPXF5otbY0gdevd1g23r2TvaeGphc+vLpkWZhMtWlGLXtSiE7WYjFr0oxZNauFVi+wyhKNQC69aoLSgBUqPWnhK0kOZpBaekhQoDCA1A9Arm1LVDovRKguCPEAveNimdzm/GV5ueLDgrtPp8Zuck2a2TNpfuUPxe+5Q0G2JpPXOKHgO584n8uJFX22ZA9Inm6kI7iPAEeFQX3cwLTGjRvb1TDDtGU1sGKaY+xvuh4LlRm/NwWsuDoad4kB8G74K86VhNDzCxwQzqXR8JNK4dyUGlo3v2GYpmTTT1z+/r1EN7ye3Z3ycQuf3tVMWmSELSp0hC8Jny/C5crwzPdjg5ivkCjaIWvAaK2uzNobKBUJlzzQCimmofC7k4AGC8GSYLVs2OHhwaIJ0Efx8vhIah0a3bWIIzu7n1H1fd0tq1NG0bE/idFE7qAifpmiXdh9xUjCuESSg+m/G1ik734WhxnOBXKQ2nqEdz1T/6Vi6lwYFXyxbx/texSyS/Ze9CPTErpE6n7oidS51NnWSuhaZdNHKCxIQCQisY30UU6TDfwZpQeFJB3uBvlQwi1pSxjMWFzZOR2hqOn3XxnNxnIuL79y7cynquWB8aa3R31W8Y7mD5Y6VO1TuSOmE0fmi00Vn6/LbLr3jytuH9W8ubjvmbvyiY3j7bZcP77zplksvv35w2+1ma68YDOIfwTWX3n7Ntl58w7WX8WljzjRijkb9E+OIDP+H0c7wTxizGf4QY5zhzzCmM7wK45AMv48xxAjAJer1GAdm+BqMfTFuBl5C/UHw/gx/CzzQ+226vgAu1gOZIcve7DIAAA==");
function warmup(codecs, memoryHeavy) {
  if (codecs === void 0 && (codecs = ["pair"]), !Array.isArray(codecs)) throw TypeError("Expected an array of payload codecs");
  if (memoryHeavy !== void 0) {
    if (!Array.isArray(memoryHeavy)) throw TypeError("Expected an array of memory flags");
    if (memoryHeavy.length !== codecs.length) throw Error("Warm-up lists must have the same length");
  }
  let mask = 0, heavy = 0;
  for (let i = 0; i < codecs.length; i++) {
    if (codecs[i] !== "pair") throw failure(9);
    let bit = 1, flag = memoryHeavy ? memoryHeavy[i] : !1;
    if (typeof flag != "boolean") throw TypeError("Expected boolean memory flags");
    mask |= bit, flag && bit === 1 && (heavy = 1);
  }
  warmWasm(api, mask, heavy);
}
function binary(text) {
  return runWasm(api, text, !0, 2, !1);
}
export {
  binary,
  warmup
};
