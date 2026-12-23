//! DNS mínimo: cualquier nombre *.test (incluidos subdominios) apunta a 127.0.0.1.
//! Windows le pregunta solo por .test gracias a una regla NRPT.
use std::io;
use std::net::UdpSocket;

/// Construye la respuesta a una consulta; None si el paquete no se entiende.
pub fn answer(q: &[u8]) -> Option<Vec<u8>> {
    // Una consulta normal: cabecera de 12 bytes y exactamente una pregunta.
    if q.len() < 12 || q[2] & 0x80 != 0 || q[4..6] != [0, 1] {
        return None;
    }
    let mut i = 12;
    let mut last = Vec::new();
    loop {
        let len = *q.get(i)? as usize;
        i += 1;
        if len == 0 {
            break;
        }
        if len > 63 {
            return None;
        }
        last = q.get(i..i + len)?.to_ascii_lowercase();
        i += len;
    }
    let qtype = q.get(i..i + 2)?;
    let end = i + 4;
    let question = q.get(12..end)?;
    let ours = last == b"test";
    let with_ip = ours && qtype == [0, 1];

    let mut r = vec![q[0], q[1], 0x84 | (q[2] & 0x01), if ours { 0 } else { 5 }];
    r.extend([0, 1, 0, with_ip as u8, 0, 0, 0, 0]);
    r.extend_from_slice(question);
    if with_ip {
        // puntero al nombre, tipo A, clase IN, TTL 5 s, 4 bytes
        r.extend([0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 5, 0, 4, 127, 0, 0, 1]);
    }
    Some(r)
}

/// Atiende en un hilo aparte mientras la app esté abierta.
pub fn serve(addr: &str) -> io::Result<()> {
    let socket = UdpSocket::bind(addr)?;
    std::thread::spawn(move || {
        let mut buf = [0u8; 512];
        loop {
            // En Windows recv_from puede fallar por un cliente que ya cerró: se ignora.
            let Ok((n, from)) = socket.recv_from(&mut buf) else {
                std::thread::sleep(std::time::Duration::from_millis(50));
                continue;
            };
            if let Some(reply) = answer(&buf[..n]) {
                let _ = socket.send_to(&reply, from);
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(name: &str, qtype: u8) -> Vec<u8> {
        let mut q = vec![0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for part in name.split('.') {
            q.push(part.len() as u8);
            q.extend(part.bytes());
        }
        q.extend([0, 0, qtype, 0, 1]);
        q
    }

    #[test]
    fn subdominios_test_apuntan_a_local_y_el_resto_se_rechaza() {
        let r = answer(&query("cliente.barber.TEST", 1)).unwrap();
        assert_eq!(&r[r.len() - 4..], [127, 0, 0, 1]);
        assert_eq!(answer(&query("a.test", 28)).unwrap()[7], 0);
        assert_eq!(answer(&query("google.com", 1)).unwrap()[3], 5);
        assert!(answer(&[1, 2, 3]).is_none());
        assert!(answer(&query("a.test", 1)[..15]).is_none());
    }
}
