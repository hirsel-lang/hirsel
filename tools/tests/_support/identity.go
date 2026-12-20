// Disposable identities for external test peers. Uses only Go's standard
// library. Never linked into the runtime, installer, or native CI kits.
package main

import (
	"crypto"
	"crypto/ecdsa"
	"crypto/ed25519"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/pem"
	"fmt"
	"io"
	"math/big"
	"net"
	"os"
	"strconv"
	"strings"
	"time"
)

func check(err error) {
	if err != nil {
		panic(err)
	}
}
func must[T any](v T, err error) T { check(err); return v }
func write(file string, data []byte) {
	f := must(os.OpenFile(file, os.O_CREATE|os.O_EXCL|os.O_WRONLY, 0600))
	_, err := f.Write(data)
	check(err)
	check(f.Close())
}
func decoded(file string) []byte {
	data := must(os.ReadFile(file))
	if block, _ := pem.Decode(data); block != nil {
		return block.Bytes
	}
	return data
}
func encode(file, kind string, data []byte) {
	if !strings.HasSuffix(file, ".der") {
		data = pem.EncodeToMemory(&pem.Block{Type: kind, Bytes: data})
	}
	write(file, data)
}

func certificate(args []string, edwards bool) {
	// cert key common-name days issuer-cert issuer-key [SAN ...]
	var key crypto.Signer = must(ecdsa.GenerateKey(elliptic.P256(), rand.Reader))
	if edwards {
		_, priv, err := ed25519.GenerateKey(rand.Reader)
		check(err)
		key = priv
	}
	now := time.Now()
	cert := &x509.Certificate{
		SerialNumber: must(rand.Int(rand.Reader, new(big.Int).Lsh(big.NewInt(1), 128))),
		Subject:      pkix.Name{CommonName: args[2]},
		NotBefore:    now.Add(-time.Minute), NotAfter: now.AddDate(0, 0, must(strconv.Atoi(args[3]))),
		BasicConstraintsValid: true,
	}
	if cert.NotAfter.Before(cert.NotBefore) {
		cert.NotBefore = cert.NotAfter.Add(-time.Hour)
	}
	issuer, signer := cert, key
	if args[4] == "ca" {
		cert.IsCA = true
		cert.KeyUsage = x509.KeyUsageCertSign | x509.KeyUsageCRLSign
	} else {
		cert.KeyUsage = x509.KeyUsageDigitalSignature
		cert.ExtKeyUsage = []x509.ExtKeyUsage{x509.ExtKeyUsageServerAuth}
		if args[4] != "-" {
			issuer = must(x509.ParseCertificate(decoded(args[4])))
			signer = must(x509.ParsePKCS8PrivateKey(decoded(args[5]))).(crypto.Signer)
		}
		for _, s := range args[6:] {
			kind, value, ok := strings.Cut(s, ":")
			if !ok {
				panic(s)
			}
			switch kind {
			case "DNS":
				cert.DNSNames = append(cert.DNSNames, value)
			case "IP":
				ip := net.ParseIP(value)
				if ip == nil {
					panic(s)
				}
				cert.IPAddresses = append(cert.IPAddresses, ip)
			default:
				panic(s)
			}
		}
	}
	raw := must(x509.CreateCertificate(rand.Reader, cert, issuer, key.Public(), signer))
	encode(args[0], "CERTIFICATE", raw)
	encode(args[1], "PRIVATE KEY", must(x509.MarshalPKCS8PrivateKey(key)))
}
func main() {
	args := os.Args[2:]
	var out []byte
	switch os.Args[1] {
	case "cert":
		certificate(args, false)
	case "cert-ed25519":
		certificate(args, true)
	case "spki":
		out = must(x509.ParseCertificate(decoded(args[0]))).RawSubjectPublicKeyInfo
	case "der":
		out = decoded(args[0])
	case "ed25519":
		pub, priv, err := ed25519.GenerateKey(rand.Reader)
		check(err)
		if len(args) != 0 {
			write(args[0], must(x509.MarshalPKCS8PrivateKey(priv)))
		}
		out = pub
	case "sign":
		key := must(x509.ParsePKCS8PrivateKey(decoded(args[0]))).(ed25519.PrivateKey)
		out = ed25519.Sign(key, must(io.ReadAll(os.Stdin)))
	case "es256":
		key := must(ecdsa.GenerateKey(elliptic.P256(), rand.Reader))
		digest := sha256.Sum256(must(io.ReadAll(os.Stdin)))
		r, s, err := ecdsa.Sign(rand.Reader, key, digest[:])
		check(err)
		out = make([]byte, 128)
		for i, n := range []*big.Int{key.X, key.Y, r, s} {
			n.FillBytes(out[i*32 : (i+1)*32])
		}
	default:
		panic(fmt.Sprintf("unknown fixture operation %q", os.Args[1]))
	}
	_, err := os.Stdout.Write(out)
	check(err)
}
